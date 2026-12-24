//! The fill engine (T5.15, ADR-0066; spec MD-026, MD-028, MD-030, MD-049, MD-051, GED-048):
//! a form and the records a report resolved give pages of placed texts and lines. Pure: the
//! records carry their objects, the caller's closure fills special texts, nothing here reads
//! the project.

use std::collections::BTreeMap;

use seized_geom::{Point, pt};

use crate::derived::Context;
use crate::form::{AreaKind, Form, Handling, Orientation, PlaceholderText, Summation};
use crate::object::{Object, ObjectId};

/// One reported record (ADR-0066): the objects of its data elements (indexed elements by
/// slot, from 1), the group it belongs to (the header object: a device, a terminal strip)
/// and its sort keys for data headers.
#[derive(Debug, Clone, Default)]
pub struct Record<'a> {
    pub objects: BTreeMap<String, Vec<&'a Object>>,
    pub group: String,
    pub sort_keys: Vec<String>,
    /// A change of this value starts a new page (RPT-025: page-break schemes).
    pub page_break: String,
    /// The data object's name, for automatic page descriptions (MD-038).
    pub name: String,
    /// The header object (MD-038: its properties in page descriptions).
    pub header: Option<&'a Object>,
    /// The position of each object of an element output by position (DEV-060): index n of
    /// that element is the object at position n, nothing where no object has it. Elements
    /// not listed are indexed in order.
    pub positions: BTreeMap<String, Vec<i64>>,
    /// The slot an element's properties read where the format names none (TRM-016: the
    /// connection point of a point-specific row).
    pub slots: BTreeMap<String, u16>,
    /// The same for one index of an element (MD-033: the connection point a connection
    /// diagram's step reaches); before `slots`.
    pub index_slots: BTreeMap<(String, u16), u16>,
    /// A form of its own, by name (RPT-028: a strip's or plug's form overrides the report
    /// settings').
    pub form: Option<String>,
    /// The device it belongs to, by name (a strip, a plug, a device tag): what manual
    /// selection picks (RPT-026); `header` is the device's object, which device filters
    /// and sorting read (RPT-024).
    pub device: String,
    /// The jumper a row's terminal joins on its external and its internal side (MD-045:
    /// generated jumper graphics), by key; empty: none.
    pub jumpers: [String; 2],
}

impl<'a> Record<'a> {
    pub fn with(element: &str, o: &'a Object) -> Record<'a> {
        let mut r = Record::default();
        r.objects.insert(element.into(), vec![o]);
        r
    }

    /// Every object of `element` at `index` (several where positions repeat one, MD-033:
    /// all targets of a first step).
    pub(crate) fn objects_at(&self, element: &str, index: u16) -> Vec<&'a Object> {
        let Some(list) = self.objects.get(element) else {
            return Vec::new();
        };
        let index = index.max(1);
        match self.positions.get(element) {
            Some(positions) => positions
                .iter()
                .zip(list)
                .filter(|(p, _)| **p == i64::from(index))
                .map(|(_, o)| *o)
                .collect(),
            None => list
                .get(usize::from(index) - 1)
                .copied()
                .into_iter()
                .collect(),
        }
    }

    pub(crate) fn object(&self, element: &str, index: u16) -> Option<&'a Object> {
        let list = self.objects.get(element)?;
        let index = index.max(1);
        match self.positions.get(element) {
            Some(positions) => positions
                .iter()
                .position(|p| *p == i64::from(index))
                .and_then(|k| list.get(k).copied()),
            None => list.get(usize::from(index) - 1).copied(),
        }
    }
}

/// The graphic a placeholder shows instead of a text.
#[derive(Debug, Clone, PartialEq)]
pub enum Graphic {
    /// A symbol of the project's libraries (MD-041).
    Symbol(crate::form::GraphicRef),
    /// The schematic macro of a part (PRE-035), by [`part_graphic_key`].
    PartMacro(String),
}

/// The key of a part's macro among the graphics a report is given.
pub fn part_graphic_key(number: &str, variant: &str) -> String {
    format!("{number}\u{1f}{variant}")
}

/// A text the fill placed.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub text: String,
    pub at: Point,
    pub size: f64,
    pub align: i64,
    pub angle: f64,
    /// How it shows ([`crate::form::Display`] code).
    pub display: i64,
    /// Its alignment box (width, height), where an image or QR code goes (GED-043, GED-047).
    pub box_size: Option<(f64, f64)>,
    /// The graphic shown instead of the text (MD-041).
    pub graphic: Option<Graphic>,
    /// The object the placeholder read, for jumps and global editing (EDT-036, EDT-061);
    /// the first record's of a combined row. Special texts and sums have none.
    pub source: Option<ObjectId>,
}

/// One (combined) row: each placeholder's text and the object it read.
struct Row {
    texts: Vec<String>,
    sources: Vec<Option<ObjectId>>,
}

/// A filled page: the form's graphics are drawn by the caller; these are its texts, the
/// row frames and where next forms go (MD-027).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Page {
    pub texts: Vec<Placed>,
    pub lines: Vec<(Point, Point)>,
    pub next_forms: Vec<(usize, Point)>,
    /// The groups (header objects) of the page's rows, in order, and the names of its first
    /// and last data objects (MD-038: automatic page descriptions).
    pub headers: Vec<String>,
    pub first: String,
    pub last: String,
}

/// What each (combined) row carries besides its texts.
#[derive(Debug, Clone, Default)]
struct RowMeta {
    group: String,
    page_break: String,
    name: String,
    /// Per conditional area (by area index), the values of its trigger properties
    /// (MD-042: "if property is changed").
    triggers: Vec<String>,
}

impl Page {
    fn note(&mut self, m: &RowMeta) {
        if self.headers.last() != Some(&m.group) && !self.headers.contains(&m.group) {
            self.headers.push(m.group.clone());
        }
        if self.first.is_empty() {
            self.first = m.name.clone();
        }
        self.last = m.name.clone();
    }
}

/// What the fill needs besides the form and the records.
pub struct Options<'c, 'a> {
    pub ctx: &'c Context<'a>,
    /// What replaces an identical consecutive text (MD-049; the project's "=").
    pub identical: String,
    /// The fewest rows of a group a dynamic form starts it with on a column (RPT-020);
    /// 0 asks nothing.
    pub min_rows: usize,
    /// What full DTs are written against (RPT-020: hide identical structure identifiers).
    pub hide_identical: Against,
    /// What stands for an individual and for a cable connection in connection placeholders
    /// (RPT-021); empty: the connection's properties.
    pub replace_connections: (String, String),
    /// RPT-021: the text, and the (object, property) pairs bound to placeholder objects with
    /// several value sets, that a form replacing variable values shows the text for.
    pub variable_values: Option<(String, std::collections::HashSet<(ObjectId, String)>)>,
}

/// What full DTs on a report leave out (RPT-020).
#[derive(Debug, Clone, Default)]
pub enum Against {
    #[default]
    Nothing,
    /// The page's identifiers; with `true` in header placeholders too.
    Page(Vec<(crate::identifier::Block, String)>, bool),
    /// The row's header object's identifiers.
    Header,
}

/// A placeholder's text for record `r` (MD-026): its format on the element's object; line
/// breaks removed without an alignment box or when the box removes them. A graphic
/// placeholder's text is its graphic's key (MD-041), turned back into the graphic when it is
/// placed.
fn value(form: &Form, p: &PlaceholderText, r: &Record<'_>, o: &Options<'_, '_>) -> String {
    let mut objects = r.objects_at(&p.record_element(), p.index);
    // A graphic placeholder carries a key, not text: its first object's.
    if p.graphic.is_some() || p.display().is_generated_graphic() {
        objects.truncate(1);
    }
    let mut texts: Vec<String> = Vec::new();
    for obj in objects {
        let t = value_of(form, p, r, o, obj);
        if !texts.contains(&t) {
            texts.push(t);
        }
    }
    // Several objects at one index (MD-033: all targets of the first step) are one text.
    texts.join(&form.multiple_separator)
}

fn value_of(
    form: &Form,
    p: &PlaceholderText,
    r: &Record<'_>,
    o: &Options<'_, '_>,
    obj: &Object,
) -> String {
    // MD-045: a jumper placeholder carries the jumper's key; the report draws it.
    match p.display() {
        crate::form::Display::JumperExternal => return r.jumpers[0].clone(),
        crate::form::Display::JumperInternal => return r.jumpers[1].clone(),
        // MD-045: a fork or cable line marker carries its object; the report draws it.
        crate::form::Display::ConnectionFork | crate::form::Display::CableLine => {
            return obj.id.to_string();
        }
        _ => {}
    }
    if p.graphic == Some(crate::form::GraphicSource::PartMacro) {
        use crate::part_reference as pr;
        let (number, variant) = if obj.class == crate::parts::CLASS {
            (crate::parts::NUMBER_KEY, crate::parts::VARIANT_KEY)
        } else {
            (pr::NUMBER_KEY, pr::VARIANT_KEY)
        };
        return match obj.text(number) {
            "" => String::new(),
            n => part_graphic_key(n, obj.text(variant)),
        };
    }
    if p.graphic.is_some() {
        return form
            .graphic_for(p, obj, &o.ctx.display)
            .map(|g| g.key())
            .unwrap_or_default();
    }
    // MD-032: an individual connection shows in a cable chart's data area only where the
    // placeholder displays all connections.
    if obj.class == crate::connection::CLASS
        && p.element.starts_with("cable_chart_data_area")
        && !p.all_connections
        && obj.text(crate::identifier::Block::Device.key()).is_empty()
    {
        return String::new();
    }
    // RPT-021: a connection may show only that it is there.
    if obj.class == crate::connection::CLASS {
        let in_cable = !obj.text(crate::identifier::Block::Device.key()).is_empty();
        let (individual, cable) = &o.replace_connections;
        let replacement = if in_cable { cable } else { individual };
        if !replacement.is_empty() {
            return replacement.clone();
        }
    }
    // RPT-021: a value a value set chose stands as the replacement text.
    if form.replace_variable_values
        && let Some((text, varied)) = &o.variable_values
        && p.format.elements.iter().any(|e| match e {
            crate::block_format::Element::Property(pe) => pe
                .path
                .iter()
                .try_fold(obj, |x, l| l.reach(o.ctx, x))
                .is_some_and(|x| varied.contains(&(x.id, pe.key.clone()))),
            _ => false,
        })
    {
        return text.clone();
    }
    // RPT-020: full DTs left without the identifiers equal to the page's or header's.
    let header_placeholder =
        form.area_of(p) == Some(AreaKind::Header) || form.area_of(p) == Some(AreaKind::DataHeader);
    let against = match &o.hide_identical {
        Against::Nothing => None,
        Against::Page(blocks, all) => (*all || !header_placeholder).then(|| blocks.clone()),
        Against::Header => r.header.map(|h| {
            crate::device_tag::blocks_of(h)
                .into_iter()
                .filter(|(b, _)| *b != crate::identifier::Block::Device)
                .collect()
        }),
    };
    let previous = o
        .ctx
        .dt_against
        .replace(against.map(|blocks| crate::device_tag::Context {
            blocks,
            ..Default::default()
        }));
    let element = p.record_element();
    let slot = r
        .index_slots
        .get(&(element.to_string(), p.index.max(1)))
        .or_else(|| r.slots.get(element.as_ref()));
    let text = match slot {
        Some(slot) => p
            .format
            .with_slot(*slot)
            .evaluate_with(o.ctx, obj, &form.tables),
        None => p.format.evaluate_with(o.ctx, obj, &form.tables),
    };
    o.ctx.dt_against.replace(previous);
    let keep_breaks = p.alignment_box.as_ref().is_some_and(|b| !b.remove_breaks);
    if keep_breaks {
        text
    } else {
        text.replace(['\r', '\n'], " ")
    }
}

/// The number a text begins with, for summation (MD-049): "12 m" counts 12.
fn number(text: &str) -> f64 {
    let t = text.trim().replace(',', ".");
    let end = t
        .char_indices()
        .find(|(k, c)| !(c.is_ascii_digit() || *c == '.' || (*k == 0 && *c == '-')))
        .map_or(t.len(), |(k, _)| k);
    t[..end].parse().unwrap_or(0.0)
}

fn format_sum(v: f64) -> String {
    if v.fract().abs() < 1e-9 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

/// The text size fitting `text` into its alignment box (GED-048), never larger than set.
fn fitted_size(p: &PlaceholderText, text: &str) -> f64 {
    let Some(b) = &p.alignment_box else {
        return p.size;
    };
    let longest = text
        .lines()
        .map(|l| l.chars().map(crate::text::glyph_width).sum::<f64>())
        .fold(0.0, f64::max);
    if longest <= 0.0 || b.width <= 0.0 {
        return p.size;
    }
    p.size.min(b.width / longest)
}

/// Records with the same values of the form's "combine in a line by" properties made one
/// (MD-051): their placeholder values joined, consecutive numbers as a range, numbers added
/// up where a placeholder asks.
fn combined(form: &Form, records: &[Record<'_>], o: &Options<'_, '_>) -> Vec<Row> {
    let rows: Vec<Row> = records
        .iter()
        .map(|r| Row {
            texts: form
                .placeholders
                .iter()
                .map(|p| value(form, p, r, o))
                .collect(),
            sources: form
                .placeholders
                .iter()
                .map(|p| r.object(&p.record_element(), p.index).map(|x| x.id))
                .collect(),
        })
        .collect();
    if form.combine_by.is_empty() {
        return rows;
    }
    // The key: the combine properties of each record's first data object.
    let key = |r: &Record<'_>| -> Vec<String> {
        let obj = r.objects.values().flatten().next();
        form.combine_by
            .iter()
            .map(|k| {
                obj.and_then(|x| x.get(k))
                    .map(|v| v.display(&o.ctx.display))
                    .unwrap_or_default()
            })
            .collect::<Vec<_>>()
            .into_iter()
            .chain(std::iter::once(r.group.clone()))
            .collect()
    };
    let mut groups: Vec<(Vec<String>, Vec<usize>)> = Vec::new();
    for (n, r) in records.iter().enumerate() {
        let k = key(r);
        match groups.iter_mut().find(|(g, _)| *g == k) {
            Some((_, members)) => members.push(n),
            None => groups.push((k, vec![n])),
        }
    }
    groups
        .into_iter()
        .map(|(_, members)| Row {
            texts: form
                .placeholders
                .iter()
                .enumerate()
                .map(|(pi, p)| {
                    let values: Vec<&str> = members
                        .iter()
                        .map(|m| rows[*m].texts[pi].as_str())
                        .collect();
                    if p.add_up_in_row || p.element == crate::cable_parts::SUMMARY_ELEMENT {
                        return format_sum(values.iter().map(|v| number(v)).sum());
                    }
                    join(&values, &form.multiple_separator, &form.range_separator)
                })
                .collect(),
            sources: rows[members[0]].sources.clone(),
        })
        .collect()
}

/// Distinct values in order, runs of consecutive trailing numbers with the same stem as
/// ranges (MD-051: "EB3/1...3").
fn join(values: &[&str], multiple: &str, range: &str) -> String {
    let mut distinct: Vec<&str> = Vec::new();
    for v in values {
        if !distinct.contains(v) {
            distinct.push(v);
        }
    }
    let split = |v: &str| -> Option<(String, i64)> {
        let digits = v.chars().rev().take_while(char::is_ascii_digit).count();
        if digits == 0 {
            return None;
        }
        let (stem, n) = v.split_at(v.len() - digits);
        Some((stem.to_string(), n.parse().ok()?))
    };
    let mut out: Vec<String> = Vec::new();
    let mut k = 0;
    while k < distinct.len() {
        let mut end = k;
        if let Some((stem, n)) = split(distinct[k]) {
            while end + 1 < distinct.len()
                && split(distinct[end + 1])
                    .is_some_and(|(s, m)| s == stem && m == n + (end + 1 - k) as i64)
            {
                end += 1;
            }
        }
        if end > k + 1 || (end == k + 1 && range != multiple) && end > k {
            let tail = split(distinct[end])
                .map(|(_, m)| m.to_string())
                .unwrap_or_default();
            out.push(format!("{}{range}{tail}", distinct[k]));
        } else {
            for v in &distinct[k..=end] {
                out.push((*v).to_string());
            }
        }
        k = end + 1;
    }
    out.join(multiple)
}

/// Fills `form` with `records` (ADR-0067 calls it per report block); `special` fills the
/// special texts of each page.
pub fn fill(
    form: &Form,
    records: &[Record<'_>],
    o: &Options<'_, '_>,
    special: impl Fn(&crate::form::SpecialText, usize) -> String,
) -> Vec<Page> {
    let rows = combined(form, records, o);
    // MD-042: the trigger properties of the conditional areas, of the record's first object.
    let triggers = |r: &Record<'_>| -> Vec<String> {
        let obj = r
            .header
            .or_else(|| r.objects.values().flatten().next().copied());
        form.areas
            .iter()
            .map(|a| {
                if a.kind() != AreaKind::Conditional {
                    return String::new();
                }
                // MD-029: a sub-form's area is chosen by its filter.
                if a.condition.trigger() == crate::form::Trigger::SubForm {
                    let matched = a
                        .condition
                        .filter
                        .as_ref()
                        .is_some_and(|f| obj.is_some_and(|x| f.matches(x, &o.ctx.display)));
                    return if matched { "1".into() } else { String::new() };
                }
                a.condition
                    .properties
                    .iter()
                    .map(|k| {
                        obj.and_then(|x| crate::derived::value(o.ctx, x, k, 0))
                            .map(|v| v.display(&o.ctx.display))
                            .unwrap_or_default()
                    })
                    .collect::<Vec<_>>()
                    .join("\u{1}")
            })
            .collect()
    };
    let meta = |r: &Record<'_>| RowMeta {
        group: r.group.clone(),
        page_break: r.page_break.clone(),
        name: r.name.clone(),
        triggers: triggers(r),
    };
    let metas: Vec<RowMeta> = if form.combine_by.is_empty() {
        records.iter().map(meta).collect()
    } else {
        // Combined rows keep the group of their first member.
        let mut seen: Vec<String> = Vec::new();
        let mut out = Vec::new();
        for r in records {
            let mut k = vec![r.group.clone()];
            k.extend(form.combine_by.iter().map(|c| {
                r.objects
                    .values()
                    .flatten()
                    .next()
                    .and_then(|x| x.get(c))
                    .map(|v| v.display(&o.ctx.display))
                    .unwrap_or_default()
            }));
            let key = k.join("\u{1}");
            if !seen.contains(&key) {
                seen.push(key);
                out.push(meta(r));
            }
        }
        out
    };
    let mut pages = match form.handling() {
        Handling::Static => fill_static(form, &rows, &o.identical, &metas),
        Handling::Dynamic => fill_dynamic(form, &rows, &metas, o.min_rows),
    };
    for (n, page) in pages.iter_mut().enumerate() {
        for t in &form.special_texts {
            let text = special(t, n);
            if !text.is_empty() {
                page.texts.push(Placed {
                    text,
                    at: t.at,
                    size: t.size,
                    align: t.align,
                    angle: 0.0,
                    display: 0,
                    box_size: None,
                    graphic: None,
                    source: None,
                });
            }
        }
        for (k, nf) in form.next_forms.iter().enumerate() {
            page.next_forms.push((k, nf.at));
        }
    }
    pages
}

/// Where cell `c` of a page lies (MD-030): by row, a column's rows fill first; by column, a
/// band's columns. The signs of the column width and row height give the direction.
fn cell(form: &Form, c: usize) -> (f64, f64) {
    let (cols, rows) = (form.columns.max(1) as usize, form.rows.max(1) as usize);
    let (col, row) = match form.orientation() {
        Orientation::ByRow => (c / rows, c % rows),
        Orientation::ByColumn => (c % cols, c / cols),
    };
    (
        col as f64 * form.column_width,
        -(row as f64) * form.row_height,
    )
}

/// `text` wrapped to lines at most `width` mm wide at `size` (MD-045 dynamic text boxes):
/// breaks only at blanks and after hyphens, and at the breaks it has; a word without either
/// overflows on a line of its own.
pub fn wrap(text: &str, width: f64, size: f64) -> String {
    let max = width / size + 1e-9;
    let w = |s: &str| s.chars().map(crate::text::glyph_width).sum::<f64>();
    let mut out: Vec<String> = Vec::new();
    for line in text.split('\n') {
        // Pieces each ending at a break opportunity: after a blank or a hyphen.
        let mut pieces: Vec<String> = Vec::new();
        let mut cur = String::new();
        for c in line.chars() {
            cur.push(c);
            if c == ' ' || c == '-' {
                pieces.push(std::mem::take(&mut cur));
            }
        }
        if !cur.is_empty() {
            pieces.push(cur);
        }
        let mut current = String::new();
        for piece in pieces {
            if !current.is_empty() && w(current.trim_end()) + w(piece.trim_end()) > max {
                out.push(current.trim_end().to_string());
                current.clear();
            }
            current.push_str(&piece);
        }
        out.push(current.trim_end().to_string());
    }
    out.join("\n")
}

fn place(p: &PlaceholderText, text: String, dx: f64, dy: f64) -> Placed {
    let graphic = match p.graphic {
        None => None,
        Some(_) if text.is_empty() => None,
        Some(crate::form::GraphicSource::PartMacro) => Some(Graphic::PartMacro(text.clone())),
        Some(_) => crate::form::GraphicRef::from_key(&text).map(Graphic::Symbol),
    };
    let text = match &p.alignment_box {
        Some(b) if b.wrap && b.width > 0.0 && graphic.is_none() => wrap(&text, b.width, p.size),
        _ => text,
    };
    Placed {
        size: fitted_size(p, &text),
        text: if graphic.is_some() {
            String::new()
        } else {
            text
        },
        at: pt(p.at.x + dx, p.at.y + dy),
        align: p.align,
        angle: p.angle,
        display: p.display,
        box_size: p.alignment_box.as_ref().map(|b| (b.width, b.height)),
        graphic,
        source: None,
    }
}

/// [`place`] for a row's placeholder `k`: with the object it read.
fn place_from(p: &PlaceholderText, row: &Row, k: usize, text: String, dx: f64, dy: f64) -> Placed {
    Placed {
        source: row.sources[k],
        ..place(p, text, dx, dy)
    }
}

/// Running sums of a summation placeholder: this page's and everything before it.
#[derive(Default, Clone, Copy)]
struct Sums {
    page: f64,
    carried: f64,
}

fn summed(s: Summation, sums: Sums, last: bool, total: f64) -> Option<String> {
    match s {
        Summation::None => None,
        Summation::Subtotal => Some(format_sum(sums.page)),
        Summation::SubtotalCarry => Some(format_sum(sums.page + sums.carried)),
        Summation::Carry => Some(format_sum(sums.carried)),
        Summation::Total => Some(if last {
            format_sum(total)
        } else {
            String::new()
        }),
    }
}

/// A static form (MD-030): every record a cell; pages of columns × rows cells. Placeholders
/// with a summation stand once per page and add up the page's data (MD-049).
fn fill_static(form: &Form, rows: &[Row], identical: &str, metas: &[RowMeta]) -> Vec<Page> {
    let per_page = (form.columns.max(1) * form.rows.max(1)) as usize;
    // Pages of at most `per_page` rows, a new one where the page-break value changes
    // (RPT-025); each chunk keeps the index of its first row.
    let mut bounds: Vec<(usize, usize)> = Vec::new();
    let mut from = 0;
    for n in 1..=rows.len() {
        let breaks = n < rows.len()
            && metas.get(n).map(|m| &m.page_break) != metas.get(n - 1).map(|m| &m.page_break);
        if n == rows.len() || n - from == per_page || breaks {
            bounds.push((from, n));
            from = n;
        }
    }
    let chunks: Vec<(usize, &[Row])> = if rows.is_empty() {
        vec![(0, &[])]
    } else {
        bounds.iter().map(|(a, b)| (*a, &rows[*a..*b])).collect()
    };
    let n_pages = chunks.len();
    let data: Vec<usize> = (0..form.placeholders.len())
        .filter(|k| form.placeholders[*k].summation() == Summation::None)
        .collect();
    let sum_of = |k: usize, rows: &[Row]| -> f64 { rows.iter().map(|r| number(&r.texts[k])).sum() };
    let mut carried = vec![0.0; form.placeholders.len()];
    let mut pages = Vec::new();
    for (pn, (first_row, chunk)) in chunks.iter().enumerate() {
        let chunk: &[Row] = chunk;
        let mut page = Page::default();
        let mut previous: Vec<Option<String>> = vec![None; form.placeholders.len()];
        for (c, row) in chunk.iter().enumerate() {
            if let Some(m) = metas.get(first_row + c) {
                page.note(m);
            }
            let (dx, dy) = cell(form, c);
            for &k in &data {
                let p = &form.placeholders[k];
                let mut text = row.texts[k].clone();
                if p.replace_identical
                    && previous[k].as_deref() == Some(text.as_str())
                    && !text.is_empty()
                {
                    previous[k] = Some(text.clone());
                    text = identical.to_string();
                } else {
                    previous[k] = Some(text.clone());
                }
                if !text.is_empty() {
                    page.texts.push(place_from(p, row, k, text, dx, dy));
                }
            }
            if form.row_frames {
                frame(form, &mut page, dx, dy);
            }
        }
        for (k, p) in form.placeholders.iter().enumerate() {
            if p.summation() == Summation::None {
                continue;
            }
            // A summed placeholder adds up the values of the data placeholder of the same
            // element and format.
            let source = data
                .iter()
                .copied()
                .find(|d| {
                    form.placeholders[*d].record_element() == p.record_element()
                        && form.placeholders[*d].format == p.format
                })
                .unwrap_or(k);
            let page_sum = sum_of(source, chunk);
            let total: f64 = rows.iter().map(|r| number(&r.texts[source])).sum();
            let sums = Sums {
                page: page_sum,
                carried: carried[k],
            };
            if let Some(text) = summed(p.summation(), sums, pn + 1 == n_pages, total)
                && !text.is_empty()
            {
                page.texts.push(place(p, text, 0.0, 0.0));
            }
            carried[k] += page_sum;
        }
        pages.push(page);
    }
    pages
}

fn frame(form: &Form, page: &mut Page, dx: f64, dy: f64) {
    let (x0, y0) = (form.origin.x + dx, form.origin.y + dy);
    let (x1, y1) = (
        x0 + form.column_width.abs().max(1.0),
        y0 - form.row_height.abs(),
    );
    for (a, b) in [
        ((x0, y0), (x1, y0)),
        ((x1, y0), (x1, y1)),
        ((x1, y1), (x0, y1)),
        ((x0, y1), (x0, y0)),
    ] {
        page.lines.push((pt(a.0, a.1), pt(b.0, b.1)));
    }
}

/// A dynamic form (MD-028): per page the header, then per group its data header, its data
/// rows and its data footer, the footer once at the end; a page holds rows × row height of
/// data below the header, in as many columns as the form has.
fn fill_dynamic(form: &Form, rows: &[Row], metas: &[RowMeta], min_rows: usize) -> Vec<Page> {
    let groups: Vec<String> = metas.iter().map(|m| m.group.clone()).collect();
    let groups = groups.as_slice();
    let area = |k: AreaKind| form.area(k);
    let in_area = |k: AreaKind| -> Vec<usize> {
        (0..form.placeholders.len())
            .filter(|i| form.area_of(&form.placeholders[*i]) == Some(k))
            .collect()
    };
    let header_ps = in_area(AreaKind::Header);
    let data_header_ps = in_area(AreaKind::DataHeader);
    let data_ps = in_area(AreaKind::Data);
    let data_footer_ps = in_area(AreaKind::DataFooter);
    let footer_ps = in_area(AreaKind::Footer);
    let free_ps: Vec<usize> = (0..form.placeholders.len())
        .filter(|i| form.area_of(&form.placeholders[*i]).is_none())
        .collect();
    // MD-042: each conditional area with its placeholders.
    let conditional: Vec<(usize, Vec<usize>)> = form
        .areas
        .iter()
        .enumerate()
        .filter(|(_, a)| a.kind() == AreaKind::Conditional)
        .map(|(ai, _)| {
            let ps = (0..form.placeholders.len())
                .filter(|i| form.area_index_of(&form.placeholders[*i]) == Some(ai))
                .collect();
            (ai, ps)
        })
        .collect();
    let start = area(AreaKind::Header)
        .or(area(AreaKind::DataHeader))
        .or(area(AreaKind::Data))
        .map_or(form.origin.y, |a| a.top);
    let header_h = area(AreaKind::Header).map_or(0.0, |a| a.height);
    let row_h = form.row_height.abs().max(0.1);
    let budget = form.rows.max(1) as f64 * row_h;
    let data_top = area(AreaKind::Data).map_or(start, |a| a.top);
    let total_of = |k: usize| -> f64 {
        rows.iter()
            .map(|r| number(&r.texts[source_of(form, &data_ps, k)]))
            .sum()
    };

    let mut pages: Vec<Page> = Vec::new();
    let mut page = Page::default();
    let mut col = 0usize;
    let mut used = 0.0;
    let mut sums = vec![Sums::default(); form.placeholders.len()];
    let mut group_sums = vec![0.0; form.placeholders.len()];
    let put = |page: &mut Page,
               ps: &[usize],
               kind: AreaKind,
               at_top: f64,
               col: usize,
               row: Option<&Row>,
               texts: &dyn Fn(usize) -> Option<String>| {
        let a_top = form.area(kind).map_or(at_top, |a| a.top);
        let dx = col as f64 * form.column_width;
        for &k in ps {
            let p = &form.placeholders[k];
            let (text, from) = match row {
                Some(r) if p.summation() == Summation::None => (Some(r.texts[k].clone()), Some(r)),
                _ => (texts(k), None),
            };
            if let Some(text) = text.filter(|t| !t.is_empty()) {
                page.texts.push(match from {
                    Some(r) => place_from(p, r, k, text, dx, at_top - a_top),
                    None => place(p, text, dx, at_top - a_top),
                });
            }
        }
    };
    // The cursor: where the next area goes, measured from the start.
    let new_page = |pages: &mut Vec<Page>, page: &mut Page, sums: &mut Vec<Sums>| {
        for s in sums.iter_mut() {
            s.carried += s.page;
            s.page = 0.0;
        }
        pages.push(std::mem::take(page));
    };
    // A conditional area at `y` of column `col`, its height used (MD-042: "adjust height"
    // takes a data row's).
    let conditional_at =
        |page: &mut Page, ai: usize, ps: &[usize], y: f64, col: usize, row: Option<&Row>| -> f64 {
            let a = &form.areas[ai];
            let dx = col as f64 * form.column_width;
            // Its graphics' straight sides, moved with it.
            for s in &form.graphics.shapes {
                if form.conditional_area_of(s) == Some(ai) {
                    let v = s.vertices();
                    let closed = !matches!(
                        s,
                        seized_geom::Shape::Line { .. }
                            | seized_geom::Shape::Polyline { closed: false, .. }
                    );
                    let n = v.len();
                    for i in 0..n {
                        if i + 1 == n && !closed {
                            break;
                        }
                        let (p, q) = (v[i], v[(i + 1) % n]);
                        page.lines.push((
                            Point::new(p.x + dx, p.y + y - a.top),
                            Point::new(q.x + dx, q.y + y - a.top),
                        ));
                    }
                }
            }
            for &k in ps {
                let p = &form.placeholders[k];
                let text = row.map(|r| r.texts[k].clone()).unwrap_or_default();
                if !text.is_empty() {
                    page.texts.push(match row {
                        Some(r) => place_from(p, r, k, text, dx, y - a.top),
                        None => place(p, text, dx, y - a.top),
                    });
                }
            }
            if a.condition.adjust_height {
                row_h
            } else {
                a.height
            }
        };
    let fires = |t: crate::form::Trigger| {
        conditional
            .iter()
            .filter(move |(ai, _)| form.areas[*ai].condition.trigger() == t)
    };
    let mut previous_group: Option<&str> = None;
    let mut header_done = false;
    for (n, row) in rows.iter().enumerate() {
        let group = groups.get(n).map(String::as_str).unwrap_or("");
        let new_group = previous_group != Some(group);
        // RPT-025: a changed page-break value starts a new page.
        let breaks =
            n > 0 && metas.get(n).map(|m| &m.page_break) != metas.get(n - 1).map(|m| &m.page_break);
        if breaks {
            put(
                &mut page,
                &footer_ps,
                AreaKind::Footer,
                area(AreaKind::Footer).map_or(0.0, |a| a.top),
                0,
                None,
                &|k| summed(form.placeholders[k].summation(), sums[k], false, 0.0),
            );
            new_page(&mut pages, &mut page, &mut sums);
            col = 0;
            used = 0.0;
            header_done = false;
        }
        // RPT-020: a new group needs room for its first rows (min_rows, or all of it).
        let first_rows = if new_group && min_rows > 0 {
            let len = groups[n..]
                .iter()
                .take_while(|g| g.as_str() == group)
                .count();
            min_rows.min(len).max(1)
        } else {
            1
        };
        let need = row_h * first_rows as f64
            + if new_group {
                area(AreaKind::DataHeader).map_or(0.0, |a| a.height)
            } else {
                0.0
            };
        // A fresh column takes the row whatever it needs: moving on would not make room.
        if used > 0.0 && used + need > budget + 1e-9 {
            // MD-042: the areas at every end of a column.
            for (ai, ps) in fires(crate::form::Trigger::EveryColumnEnd) {
                let y = start - header_h - used;
                used += conditional_at(&mut page, *ai, ps, y, col, rows.get(n.saturating_sub(1)));
            }
            col += 1;
            used = 0.0;
            if col >= form.columns.max(1) as usize {
                put(
                    &mut page,
                    &footer_ps,
                    AreaKind::Footer,
                    area(AreaKind::Footer).map_or(0.0, |a| a.top),
                    0,
                    None,
                    &|k| summed(form.placeholders[k].summation(), sums[k], false, 0.0),
                );
                new_page(&mut pages, &mut page, &mut sums);
                col = 0;
                header_done = false;
            }
        }
        if !header_done
            || (col > 0
                && area(AreaKind::Header).is_some_and(|a| a.reuse_for_new_column)
                && used == 0.0)
        {
            put(
                &mut page,
                &header_ps,
                AreaKind::Header,
                start,
                col,
                Some(row),
                &|k| summed(form.placeholders[k].summation(), sums[k], false, 0.0),
            );
            // Free placeholders print once per page, from the first object on it.
            if !header_done {
                for &k in &free_ps {
                    let p = &form.placeholders[k];
                    if p.summation() == Summation::None && !row.texts[k].is_empty() {
                        page.texts
                            .push(place_from(p, row, k, row.texts[k].clone(), 0.0, 0.0));
                    }
                }
            }
            header_done = true;
        }
        let top_y = start - header_h - used;
        if new_group {
            if let Some(dh) = area(AreaKind::DataHeader) {
                put(
                    &mut page,
                    &data_header_ps,
                    AreaKind::DataHeader,
                    top_y,
                    col,
                    Some(row),
                    &|k| summed(form.placeholders[k].summation(), sums[k], false, 0.0),
                );
                if !dh.no_line_feed {
                    used += dh.height;
                }
            }
            for g in group_sums.iter_mut() {
                *g = 0.0;
            }
            previous_group = Some(group);
        }
        if let Some(m) = metas.get(n) {
            page.note(m);
        }
        // MD-042: the conditional areas whose condition this row meets, before it.
        for (ai, ps) in &conditional {
            let c = &form.areas[*ai].condition;
            use crate::form::Trigger as T;
            let fire = match c.trigger() {
                T::PropertyChanged => {
                    n > 0
                        && metas.get(n).map(|m| m.triggers.get(*ai))
                            != metas.get(n - 1).map(|m| m.triggers.get(*ai))
                }
                T::ObjectChange => {
                    n > 0 && metas.get(n).map(|m| &m.name) != metas.get(n - 1).map(|m| &m.name)
                }
                T::FirstColumnStart => n == 0,
                T::EveryColumnStart => used == 0.0,
                T::EveryNthLine => c.every > 0 && n > 0 && n % c.every as usize == 0,
                // Sub-forms take the data row's place, below.
                T::EveryColumnEnd | T::LastColumnEnd | T::SubForm => false,
            };
            if fire {
                let y = start - header_h - used;
                used += conditional_at(&mut page, *ai, ps, y, col, Some(row));
            }
        }
        // MD-029: the conditional forms matching the object, in dialog order, instead of the
        // main form's data area.
        let subs: Vec<&(usize, Vec<usize>)> = conditional
            .iter()
            .filter(|(ai, _)| {
                form.areas[*ai].condition.trigger() == crate::form::Trigger::SubForm
                    && metas
                        .get(n)
                        .and_then(|m| m.triggers.get(*ai))
                        .is_some_and(|t| t == "1")
            })
            .collect();
        if subs.is_empty() {
            let y = start - header_h - used;
            put(
                &mut page,
                &data_ps,
                AreaKind::Data,
                y.min(data_top),
                col,
                Some(row),
                &|_| None,
            );
            if form.row_frames {
                frame(
                    form,
                    &mut page,
                    col as f64 * form.column_width,
                    y - data_top,
                );
            }
            used += row_h;
        } else {
            for (ai, ps) in subs {
                let y = start - header_h - used;
                used += conditional_at(&mut page, *ai, ps, y, col, Some(row));
            }
        }
        for k in 0..form.placeholders.len() {
            let src = source_of(form, &data_ps, k);
            let v = number(&row.texts[src]);
            sums[k].page += v;
            group_sums[k] += v;
        }
        // The group ends: its data footer with the group's subtotal (MD-049).
        let ends = groups.get(n + 1).map(String::as_str) != Some(group);
        if ends && let Some(df) = area(AreaKind::DataFooter) {
            let y = start - header_h - used;
            let gs = group_sums.clone();
            put(
                &mut page,
                &data_footer_ps,
                AreaKind::DataFooter,
                y,
                col,
                None,
                &|k| {
                    let p = &form.placeholders[k];
                    match p.summation() {
                        Summation::Subtotal => Some(format_sum(gs[k])),
                        s => summed(s, sums[k], n + 1 == rows.len(), total_of(k)),
                    }
                },
            );
            used += df.height;
        }
    }
    // MD-042: the areas at the end of the last column.
    for t in [
        crate::form::Trigger::EveryColumnEnd,
        crate::form::Trigger::LastColumnEnd,
    ] {
        for (ai, ps) in fires(t) {
            let y = start - header_h - used;
            used += conditional_at(&mut page, *ai, ps, y, col, rows.last());
        }
    }
    put(
        &mut page,
        &footer_ps,
        AreaKind::Footer,
        area(AreaKind::Footer).map_or(0.0, |a| a.top),
        0,
        None,
        &|k| summed(form.placeholders[k].summation(), sums[k], true, total_of(k)),
    );
    pages.push(page);
    pages
}

/// The data placeholder a summed one adds up: the same element and format in the data area.
fn source_of(form: &Form, data_ps: &[usize], k: usize) -> usize {
    let p = &form.placeholders[k];
    data_ps
        .iter()
        .copied()
        .find(|d| {
            form.placeholders[*d].record_element() == p.record_element()
                && form.placeholders[*d].format == p.format
        })
        .unwrap_or(k)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_format::{BlockFormat, Element};
    use crate::form::{AlignmentBox, Area, Display};
    use crate::format::Choice;
    use crate::object::Document;
    use crate::value::Value;

    fn ctx_doc() -> Document {
        Document::new()
    }

    fn fmt_settings() -> crate::settings::Settings {
        crate::settings::Settings::new(crate::settings::SettingsRegistry::standard())
    }

    fn prop(key: &str) -> BlockFormat {
        BlockFormat::of_property(key)
    }

    fn ph(x: f64, y: f64, key: &str) -> PlaceholderText {
        PlaceholderText {
            at: pt(x, y),
            element: "record".into(),
            index: 0,
            format: prop(key),
            size: 2.5,
            align: 0,
            angle: 0.0,
            summation: Summation::None.code(),
            add_up_in_row: false,
            replace_identical: false,
            all_connections: false,
            form_positions: 0,
            alignment_box: None,
            display: Display::Text.code(),
            graphic: None,
        }
    }

    fn objects(values: &[(&str, &str)]) -> Vec<Object> {
        values
            .iter()
            .map(|(n, q)| {
                let mut o = Object::new("record");
                o.props.insert_raw("name", 0, Value::Text((*n).into()));
                o.props.insert_raw("count", 0, Value::Text((*q).into()));
                o
            })
            .collect()
    }

    fn run(form: &Form, objs: &[Object], groups: &[&str]) -> Vec<Page> {
        run_with(form, objs, groups, 0)
    }

    fn run_with(form: &Form, objs: &[Object], groups: &[&str], min_rows: usize) -> Vec<Page> {
        run_full(form, objs, groups, min_rows, None)
    }

    fn run_full(
        form: &Form,
        objs: &[Object],
        groups: &[&str],
        min_rows: usize,
        variable_values: Option<(String, std::collections::HashSet<(ObjectId, String)>)>,
    ) -> Vec<Page> {
        let doc = ctx_doc();
        let settings = fmt_settings();
        let fmt =
            crate::value::DisplayFormat::from_settings(&settings, crate::value::Lang::new("en"));
        let ctx = Context::new(&doc, &settings, fmt);
        let records: Vec<Record<'_>> = objs
            .iter()
            .enumerate()
            .map(|(k, o)| {
                let mut r = Record::with("record", o);
                r.group = groups.get(k).map(|g| g.to_string()).unwrap_or_default();
                r
            })
            .collect();
        fill(
            form,
            &records,
            &Options {
                ctx: &ctx,
                identical: "=".into(),
                min_rows,
                hide_identical: Against::Nothing,
                replace_connections: Default::default(),
                variable_values,
            },
            |_, _| String::new(),
        )
    }

    fn texts(p: &Page) -> Vec<&str> {
        p.texts.iter().map(|t| t.text.as_str()).collect()
    }

    #[test]
    fn a_value_from_a_value_set_shows_the_replacement_text() {
        // RPT-021: a form replacing variable values writes the project's text for a
        // property bound to a placeholder object with several value sets, and the value
        // for every other property or object; with the form option off, the values.
        let mut f = Form::new("T", "summarized_parts_list");
        f.rows = 10;
        f.row_height = 8.0;
        f.placeholders.push(ph(10.0, 200.0, "name"));
        f.placeholders.push(ph(50.0, 200.0, "count"));
        let objs = objects(&[("A", "5.5"), ("B", "2")]);
        let varied = Some((
            "Variable".to_string(),
            [(objs[0].id, "count".to_string())].into_iter().collect(),
        ));
        assert_eq!(
            texts(&run_full(&f, &objs, &[], 0, varied.clone())[0]),
            ["A", "5.5", "B", "2"],
            "the form option off"
        );
        f.replace_variable_values = true;
        assert_eq!(
            texts(&run_full(&f, &objs, &[], 0, varied)[0]),
            ["A", "Variable", "B", "2"]
        );
    }

    #[test]
    fn thirty_records_fill_three_of_four_columns() {
        // MD-030 acceptance: 4 columns, 12 rows: 30 records fill columns 1 to 3 in order,
        // top to bottom, then the next column; the column width and row height give the
        // offsets and their signs the direction.
        let mut f = Form::new("T", "parts_list");
        f.columns = 4;
        f.rows = 12;
        f.column_width = 90.0;
        f.row_height = 8.0;
        f.placeholders.push(ph(10.0, 200.0, "name"));
        let names: Vec<String> = (1..=30).map(|n| n.to_string()).collect();
        let objs = objects(&names.iter().map(|n| (n.as_str(), "1")).collect::<Vec<_>>());
        let pages = run(&f, &objs, &[]);
        assert_eq!(pages.len(), 1);
        let t = &pages[0].texts;
        assert_eq!(t[0].at, pt(10.0, 200.0));
        assert_eq!(
            t[11].at,
            pt(10.0, 200.0 - 11.0 * 8.0),
            "12th: column 1, last row"
        );
        assert_eq!(t[12].at, pt(100.0, 200.0), "13th: column 2, top");
        assert_eq!(
            t[29].at,
            pt(190.0, 200.0 - 5.0 * 8.0),
            "30th: column 3, row 6"
        );
        // Negative signs: right to left, bottom to top.
        f.column_width = -90.0;
        f.row_height = -8.0;
        let pages = run(&f, &objs, &[]);
        assert_eq!(pages[0].texts[13].at, pt(-80.0, 208.0));
        // By column: a band's columns first.
        f.column_width = 90.0;
        f.row_height = 8.0;
        f.orientation = Orientation::ByColumn.code();
        let pages = run(&f, &objs, &[]);
        assert_eq!(pages[0].texts[1].at, pt(100.0, 200.0));
        assert_eq!(pages[0].texts[4].at, pt(10.0, 192.0));
    }

    #[test]
    fn a_static_form_breaks_pages_and_adds_up_per_page_and_in_total() {
        // MD-049: "subtotal + carry over" in the footer is the running sum at each page end;
        // "total" appears on the last page only. Identical consecutive texts become "=".
        let mut f = Form::new("T", "parts_list");
        f.rows = 2;
        f.row_height = 5.0;
        let mut name = ph(10.0, 100.0, "name");
        name.replace_identical = true;
        f.placeholders.push(name);
        f.placeholders.push(ph(50.0, 100.0, "count"));
        let mut running = ph(50.0, 10.0, "count");
        running.summation = Summation::SubtotalCarry.code();
        f.placeholders.push(running);
        let mut total = ph(70.0, 10.0, "count");
        total.summation = Summation::Total.code();
        f.placeholders.push(total);
        let objs = objects(&[("A", "1"), ("A", "2"), ("B", "3"), ("C", "4"), ("D", "5")]);
        let pages = run(&f, &objs, &[]);
        assert_eq!(pages.len(), 3);
        assert_eq!(texts(&pages[0]), ["A", "1", "=", "2", "3"]);
        assert_eq!(texts(&pages[1]), ["B", "3", "C", "4", "10"]);
        assert_eq!(texts(&pages[2]), ["D", "5", "15", "15"]);
    }

    #[test]
    fn a_forms_replacement_table_wins_over_the_projects() {
        // EDT-049: form tables take priority; without one, the project's table of the index.
        use crate::block_format::{Replacement, Table, TableChoice};
        let mut f = Form::new("T", "parts_list");
        let mut p = ph(10.0, 100.0, "name");
        if let Element::Property(e) = &mut p.format.elements[0] {
            e.options.table = TableChoice::Project(2);
        }
        f.placeholders.push(p);
        let objs = objects(&[("X", "1"), ("Y", "1")]);
        assert_eq!(
            texts(&run(&f, &objs, &[])[0]),
            ["X", "Y"],
            "no table anywhere"
        );
        f.tables.insert(
            2,
            Table {
                rows: vec![Replacement {
                    value: "X".into(),
                    text: "from the form".into(),
                }],
            },
        );
        assert_eq!(texts(&run(&f, &objs, &[])[0]), ["from the form", "Y"]);
    }

    #[test]
    fn combined_lines_join_values_and_ranges() {
        // MD-051 acceptance: pages /1, /2, /3 combine into a range; other values joined by
        // ";"; "add up in a row" sums the combined objects' values.
        assert_eq!(join(&["EB3/1", "EB3/2", "EB3/3"], ";", "..."), "EB3/1...3");
        assert_eq!(join(&["1", "3", "5", "6", "7"], ";", "..."), "1;3;5...7");
        assert_eq!(join(&["X", "X"], ";", "..."), "X");
        let mut f = Form::new("T", "parts_list");
        f.combine_by = vec!["name".into()];
        f.placeholders.push(ph(10.0, 100.0, "name"));
        let mut count = ph(50.0, 100.0, "count");
        count.add_up_in_row = true;
        f.placeholders.push(count);
        let objs = objects(&[("A", "1"), ("B", "2"), ("A", "3")]);
        let pages = run(&f, &objs, &[]);
        assert_eq!(texts(&pages[0]), ["A", "4", "B", "2"]);
    }

    #[test]
    fn line_breaks_and_alignment_boxes() {
        // MD-026 acceptance: a value with a line break shows on one line without an
        // alignment box; GED-048: a long text is fitted into its box.
        let mut f = Form::new("T", "parts_list");
        let mut boxed = ph(10.0, 100.0, "name");
        boxed.alignment_box = Some(AlignmentBox {
            width: 10.0,
            height: 5.0,
            remove_breaks: false,
            draw: false,
            wrap: false,
        });
        f.placeholders.push(ph(50.0, 100.0, "name"));
        f.placeholders.push(boxed);
        let objs = objects(&[("first\nsecond line is long", "1")]);
        let pages = run(&f, &objs, &[]);
        assert_eq!(pages[0].texts[0].text, "first second line is long");
        assert!(pages[0].texts[1].text.contains('\n'));
        assert!(pages[0].texts[1].size < 2.5, "shrunk to fit");
    }

    #[test]
    fn a_conditional_area_comes_when_its_property_changes() {
        // MD-042: "if property is changed" outputs the area, with its line, before the
        // first row whose property differs from the row before.
        let mut f = Form::new("T", "terminal_diagram");
        f.handling = crate::form::Handling::Dynamic.code();
        f.rows = 10;
        f.row_height = 5.0;
        let area = |kind: AreaKind, top: f64, height: f64| Area {
            kind: kind.code(),
            top,
            height,
            reuse_for_new_column: false,
            no_line_feed: false,
            sort_headers: 0,
            new_column_per_device: false,
            left: 0.0,
            width: 0.0,
            distribution: 0,
            condition: Default::default(),
        };
        let mut conditional = area(AreaKind::Conditional, 100.0, 3.0);
        conditional.condition = crate::form::Condition {
            trigger: crate::form::Trigger::PropertyChanged.code(),
            properties: vec!["count".into()],
            every: 0,
            adjust_height: false,
            filter: None,
        };
        f.areas = vec![area(AreaKind::Data, 200.0, 5.0), conditional];
        f.placeholders.push(ph(10.0, 198.0, "name"));
        f.placeholders.push(ph(10.0, 99.0, "name"));
        f.graphics.shapes.push(seized_geom::Shape::Line {
            a: Point::new(0.0, 100.0),
            b: Point::new(50.0, 100.0),
        });
        let objs = objects(&[("A", "1"), ("B", "1"), ("C", "2")]);
        let pages = run(&f, &objs, &[]);
        assert_eq!(texts(&pages[0]), ["A", "B", "C", "C"]);
        assert_eq!(pages[0].lines.len(), 1, "the area's line, once");
        // The area sits where the third row would have: two rows down from the data top.
        let (a, _) = pages[0].lines[0];
        assert!((a.y - (200.0 - 10.0)).abs() < 1e-9, "{a:?}");
        // The line stays off the page's fixed graphics.
        assert_eq!(f.conditional_area_of(&f.graphics.shapes[0]), Some(1));
    }

    #[test]
    fn an_object_matching_two_sub_forms_gets_both_in_order() {
        // MD-029 acceptance: both sub-form data blocks, in dialog order, instead of the main
        // data row; an object matching none keeps the main form's.
        use crate::filter::{Criterion, Filter, Operator, Row as FRow};
        let dynamic = |name: &str, key: &str| {
            let mut f = Form::new(name, "terminal_diagram");
            f.handling = crate::form::Handling::Dynamic.code();
            f.rows = 10;
            f.row_height = 5.0;
            f.areas = vec![Area {
                kind: AreaKind::Data.code(),
                top: 200.0,
                height: 5.0,
                reuse_for_new_column: false,
                no_line_feed: false,
                sort_headers: 0,
                new_column_per_device: false,
                left: 0.0,
                width: 0.0,
                distribution: 0,
                condition: Default::default(),
            }];
            f.placeholders.push(ph(10.0, 198.0, key));
            f
        };
        let filter = |key: &str, value: &str| Filter {
            rows: vec![FRow::Criterion(Criterion::new(key, Operator::Equal, value))],
        };
        let mut main = dynamic("Main", "name");
        main.sub_forms = vec![
            crate::form::SubForm {
                form: "Counts".into(),
                filter: filter("count", "2"),
            },
            crate::form::SubForm {
                form: "Names".into(),
                filter: filter("name", "B*"),
            },
        ];
        let counts = dynamic("Counts", "count");
        let mut names = dynamic("Names", "name");
        names.placeholders[0].at.x = 50.0;
        let merged = main.with_sub_forms(|n| match n {
            "Counts" => Some(counts.clone()),
            "Names" => Some(names.clone()),
            _ => None,
        });
        let objs = objects(&[("A", "1"), ("B", "2")]);
        let pages = run(&merged, &objs, &[]);
        assert_eq!(texts(&pages[0]), ["A", "2", "B"]);
        // The second object's blocks follow each other below the first row.
        assert!(pages[0].texts[1].at.y > pages[0].texts[2].at.y);
    }

    #[test]
    fn minimum_rows_move_a_group_that_would_start_too_late() {
        // RPT-020: combined, a device starts on the next page unless its minimum rows fit.
        let mut f = Form::new("T", "terminal_diagram");
        f.handling = crate::form::Handling::Dynamic.code();
        f.rows = 4;
        f.row_height = 5.0;
        f.areas = vec![Area {
            kind: AreaKind::Data.code(),
            top: 200.0,
            height: 5.0,
            reuse_for_new_column: false,
            no_line_feed: false,
            sort_headers: 0,
            new_column_per_device: false,
            left: 0.0,
            width: 0.0,
            distribution: 0,
            condition: Default::default(),
        }];
        f.placeholders.push(ph(10.0, 198.0, "name"));
        let objs = objects(&[
            ("A1", ""),
            ("A2", ""),
            ("A3", ""),
            ("B1", ""),
            ("B2", ""),
            ("B3", ""),
        ]);
        let groups = ["A", "A", "A", "B", "B", "B"];
        let plain = run(&f, &objs, &groups);
        let pages: Vec<Vec<&str>> = plain.iter().map(texts).collect();
        assert_eq!(pages, [vec!["A1", "A2", "A3", "B1"], vec!["B2", "B3"]]);
        let moved = run_with(&f, &objs, &groups, 2);
        let pages: Vec<Vec<&str>> = moved.iter().map(texts).collect();
        assert_eq!(pages, [vec!["A1", "A2", "A3"], vec!["B1", "B2", "B3"]]);
    }

    #[test]
    fn a_dynamic_form_repeats_data_headers_per_group_and_subtotals_in_footers() {
        // MD-028: per page the header, per group its data header, data rows and data
        // footer (MD-049: the group's subtotal), the footer with the total at the end.
        let mut f = Form::new("T", "parts_list");
        f.handling = crate::form::Handling::Dynamic.code();
        f.rows = 10;
        f.row_height = 5.0;
        let a = |kind: AreaKind, top: f64, height: f64| Area {
            kind: kind.code(),
            top,
            height,
            reuse_for_new_column: false,
            no_line_feed: false,
            sort_headers: 0,
            new_column_per_device: false,
            left: 0.0,
            width: 0.0,
            distribution: 0,
            condition: Default::default(),
        };
        f.areas = vec![
            a(AreaKind::Header, 200.0, 10.0),
            a(AreaKind::DataHeader, 190.0, 5.0),
            a(AreaKind::Data, 185.0, 5.0),
            a(AreaKind::DataFooter, 180.0, 5.0),
            a(AreaKind::Footer, 20.0, 10.0),
        ];
        f.placeholders.push(ph(10.0, 188.0, "name"));
        f.placeholders.push(ph(10.0, 183.0, "count"));
        let mut sub = ph(10.0, 178.0, "count");
        sub.summation = Summation::Subtotal.code();
        f.placeholders.push(sub);
        let mut total = ph(10.0, 15.0, "count");
        total.summation = Summation::Total.code();
        f.placeholders.push(total);
        f.check();
        let objs = objects(&[("K1", "1"), ("K1", "2"), ("K2", "4")]);
        let pages = run(&f, &objs, &["K1", "K1", "K2"]);
        assert_eq!(pages.len(), 1);
        assert_eq!(texts(&pages[0]), ["K1", "1", "2", "3", "K2", "4", "4", "7"]);
        let ys: Vec<f64> = pages[0].texts.iter().map(|t| t.at.y).collect();
        assert!(ys[0] > ys[1] && ys[1] > ys[2] && ys[2] > ys[3] && ys[3] > ys[4]);
    }

    #[test]
    fn text_wraps_at_blanks_and_after_hyphens_only() {
        // MD-045: breaks at blanks and after hyphens; a word without either overflows.
        let size = 2.5;
        let width = |n: usize| n as f64 * crate::text::glyph_width('x') * size;
        assert_eq!(
            wrap("motor protection switch", width(10), size),
            "motor\nprotection\nswitch"
        );
        assert_eq!(wrap("three-phase", width(7), size), "three-\nphase");
        assert_eq!(wrap("abcdefghijkl", width(4), size), "abcdefghijkl");
        assert_eq!(wrap("a b\nc", width(20), size), "a b\nc");
    }
}
