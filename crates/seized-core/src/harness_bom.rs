//! Project BOM IDs (T10.33; spec HPRJ-019): one project-wide identifier per distinct part
//! (part number and variant) placed in a harness project's 3D documents.
//!
//! The IDs live in one map on the project root, not on the project's stored part copies:
//! synchronizing a part with its library recopies the copy's properties, and the ID must
//! survive that. A part placed from another library with the same number and variant shares
//! the stored copy and so the ID. The pattern, initial value, counter and last issued ID sit
//! on the project root beside the map, so a new ID is undone with the placement that drew it.

use crate::command::Change;
use crate::harness_doc as hd;
use crate::object::{Document, Object, ObjectId};
use crate::props::class;
use crate::value::Value;

/// The ID pattern: each `#` a digit, everything else fixed (`"P-####"`).
pub const PATTERN_KEY: &str = "project.harness_bom_pattern";
/// The first number issued, and again after Reset.
pub const INITIAL_KEY: &str = "project.harness_bom_initial";
/// The number the next new part tries first.
pub const NEXT_KEY: &str = "project.harness_bom_next";
/// The last ID issued, for display.
pub const LAST_KEY: &str = "project.harness_bom_last";
/// The map: one `number<TAB>variant<TAB>id` line per part.
pub const IDS_KEY: &str = "project.harness_bom_ids";

pub const DEFAULT_PATTERN: &str = "####";
pub const DEFAULT_INITIAL: i64 = 1;

/// A part's Project BOM ID.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Entry {
    pub number: String,
    pub variant: String,
    pub id: String,
}

fn root(doc: &Document) -> Option<&Object> {
    doc.of_class(class::PROJECT).find(|o| o.parent.is_none())
}

/// The pattern in use.
pub fn pattern(doc: &Document) -> String {
    root(doc)
        .map(|r| r.text(PATTERN_KEY))
        .filter(|p| !p.is_empty())
        .unwrap_or(DEFAULT_PATTERN)
        .to_string()
}

/// The initial value in use.
pub fn initial(doc: &Document) -> i64 {
    root(doc)
        .and_then(|r| r.get(INITIAL_KEY))
        .and_then(Value::as_int)
        .unwrap_or(DEFAULT_INITIAL)
}

/// The last ID issued, empty before the first.
pub fn last(doc: &Document) -> String {
    root(doc)
        .map(|r| r.text(LAST_KEY).to_string())
        .unwrap_or_default()
}

/// Every part's ID, by number and variant.
pub fn entries(doc: &Document) -> Vec<Entry> {
    let Some(r) = root(doc) else {
        return Vec::new();
    };
    let mut out: Vec<Entry> = r
        .text(IDS_KEY)
        .lines()
        .filter_map(|l| {
            let mut f = l.splitn(3, '\t');
            Some(Entry {
                number: f.next()?.to_string(),
                variant: f.next()?.to_string(),
                id: f.next()?.to_string(),
            })
        })
        .collect();
    out.sort();
    out
}

/// The ID of part `number` (`variant`), if it has one.
pub fn id_of(doc: &Document, number: &str, variant: &str) -> Option<String> {
    entries(doc)
        .into_iter()
        .find(|e| e.number == number && e.variant == variant)
        .map(|e| e.id)
}

fn ids_change(root: ObjectId, all: &[Entry]) -> Change {
    let text: Vec<String> = all
        .iter()
        .map(|e| format!("{}\t{}\t{}", e.number, e.variant, e.id))
        .collect();
    Change::set(root, IDS_KEY, Value::Text(text.join("\n")))
}

/// Number `n` written into `pattern`: its digits fill the `#`s left to right, zero-padded;
/// a number with more digits than the pattern has `#`s puts the extra ones at the first.
pub fn format(pattern: &str, n: i64) -> String {
    let width = pattern.chars().filter(|c| *c == '#').count();
    let digits = format!("{n:0width$}");
    let extra = digits.len().saturating_sub(width);
    let mut d = digits.chars();
    let mut out = String::new();
    let mut first = true;
    for c in pattern.chars() {
        if c == '#' {
            if first {
                out.extend(d.by_ref().take(extra));
                first = false;
            }
            out.extend(d.next());
        } else {
            out.push(c);
        }
    }
    out
}

/// The changes setting the pattern and initial value (HPRJ-019): the pattern needs at
/// least one `#`, the initial value is not negative. IDs already issued stay.
pub fn set_pattern(doc: &Document, pattern: &str, initial: i64) -> Result<Vec<Change>, String> {
    let r = root(doc).ok_or("No project")?;
    let p = pattern.trim();
    if !p.contains('#') {
        return Err("The pattern needs at least one # for a digit".into());
    }
    if p.contains(['\t', '\n']) {
        return Err("The pattern cannot hold tabs or line breaks".into());
    }
    if initial < 0 {
        return Err("The initial value cannot be negative".into());
    }
    let mut out = vec![
        Change::set(r.id, PATTERN_KEY, Value::Text(p.into())),
        Change::set(r.id, INITIAL_KEY, Value::Int(initial)),
    ];
    // Before the first ID the counter follows the initial value.
    if r.get(NEXT_KEY).is_none() || entries(doc).is_empty() {
        out.push(Change::set(r.id, NEXT_KEY, Value::Int(initial)));
    }
    Ok(out)
}

/// Reset (HPRJ-019): the next new part gets the initial value, unless that ID belongs to
/// another part already (then the first free one after it).
pub fn reset(doc: &Document) -> Result<Change, String> {
    let r = root(doc).ok_or("No project")?;
    Ok(Change::set(r.id, NEXT_KEY, Value::Int(initial(doc))))
}

/// The change giving part `number` (`variant`) the ID `id` (the Project BOM IDs editor):
/// not empty, and no other part's.
pub fn set_id(doc: &Document, number: &str, variant: &str, id: &str) -> Result<Change, String> {
    let r = root(doc).ok_or("No project")?;
    let id = id.trim();
    if id.is_empty() {
        return Err("The Project BOM ID cannot be empty".into());
    }
    if id.contains(['\t', '\n']) {
        return Err("The Project BOM ID cannot hold tabs or line breaks".into());
    }
    let mut all = entries(doc);
    if let Some(other) = all
        .iter()
        .find(|e| e.id == id && !(e.number == number && e.variant == variant))
    {
        return Err(format!("{id} belongs to {} already", other.number));
    }
    let e = all
        .iter_mut()
        .find(|e| e.number == number && e.variant == variant)
        .ok_or_else(|| format!("{number} has no Project BOM ID"))?;
    e.id = id.to_string();
    Ok(ids_change(r.id, &all))
}

/// The project rule giving placed parts their IDs (HPRJ-019). It acts on placements only,
/// so a project without harness documents is not affected.
pub struct Rules;

impl crate::command::Rules for Rules {
    fn derive(&self, doc: &Document, applied: &[Change]) -> Vec<Change> {
        derive(doc, applied)
    }

    fn check(&self, _: &Document, _: &[Change]) -> Result<(), String> {
        Ok(())
    }
}

/// The IDs new placements need (HPRJ-019): a part placed for the first time gets the next
/// free ID of the pattern; one placed before keeps its own.
pub fn derive(doc: &Document, applied: &[Change]) -> Vec<Change> {
    let wanted: Vec<(String, String)> = applied
        .iter()
        .filter_map(|c| match c {
            Change::Insert(o) => Some(o.id),
            Change::SetProp { id, key, .. } if key == hd::PART_KEY || key == hd::VARIANT_KEY => {
                Some(*id)
            }
            _ => None,
        })
        .filter_map(|id| doc.get(id))
        .filter(|o| o.class == hd::PLACEMENT_CLASS)
        .map(|o| {
            (
                o.text(hd::PART_KEY).to_string(),
                o.text(hd::VARIANT_KEY).to_string(),
            )
        })
        .filter(|(n, _)| !n.is_empty())
        .collect();
    if wanted.is_empty() {
        return Vec::new();
    }
    let Some(r) = root(doc) else {
        return Vec::new();
    };
    let mut all = entries(doc);
    let pattern = pattern(doc);
    let mut next = r
        .get(NEXT_KEY)
        .and_then(Value::as_int)
        .unwrap_or_else(|| initial(doc));
    let mut last = None;
    for (number, variant) in wanted {
        if all
            .iter()
            .any(|e| e.number == number && e.variant == variant)
        {
            continue;
        }
        let id = loop {
            let id = format(&pattern, next);
            next += 1;
            if !all.iter().any(|e| e.id == id) {
                break id;
            }
        };
        last = Some(id.clone());
        all.push(Entry {
            number,
            variant,
            id,
        });
    }
    let Some(last) = last else {
        return Vec::new();
    };
    vec![
        ids_change(r.id, &all),
        Change::set(r.id, NEXT_KEY, Value::Int(next)),
        Change::set(r.id, LAST_KEY, Value::Text(last)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::object::Object;

    /// A document with a project root.
    fn project() -> Document {
        let mut doc = Document::new();
        doc.insert(Object::new(class::PROJECT));
        doc
    }

    fn place(doc: &mut Document, number: &str) {
        let mut o = Object::new(hd::PLACEMENT_CLASS);
        o.props
            .insert_raw(hd::PART_KEY, 0, Value::Text(number.into()));
        let applied = vec![Change::Insert(o.clone())];
        doc.insert(o);
        let cs = derive(doc, &applied);
        apply_raw(doc, cs);
    }

    /// Applies the property changes `cs` (all this module makes).
    #[test]
    fn reset_skips_an_id_another_part_holds_and_ids_stay_unique() {
        let mut doc = project();
        assert!(set_pattern(&doc, "P-", 1).is_err(), "no digit");
        let cs = set_pattern(&doc, "P-##", 1).unwrap();
        apply_raw(&mut doc, cs);
        place(&mut doc, "A");
        place(&mut doc, "B");
        place(&mut doc, "A");
        let ids: Vec<String> = entries(&doc).into_iter().map(|e| e.id).collect();
        assert_eq!(ids, ["P-01", "P-02"]);
        assert_eq!(last(&doc), "P-02");
        assert!(set_id(&doc, "B", "", "P-01").is_err(), "A's already");
        assert!(set_id(&doc, "B", "", " ").is_err());
        // Reset: P-01 belongs to A, so the next new part gets P-03.
        let cs = vec![reset(&doc).unwrap()];
        apply_raw(&mut doc, cs);
        place(&mut doc, "C");
        assert_eq!(id_of(&doc, "C", "").as_deref(), Some("P-03"));
        // A freed initial value is issued again after Reset.
        let cs = vec![set_id(&doc, "A", "", "X").unwrap()];
        apply_raw(&mut doc, cs);
        let cs = vec![reset(&doc).unwrap()];
        apply_raw(&mut doc, cs);
        place(&mut doc, "D");
        assert_eq!(id_of(&doc, "D", "").as_deref(), Some("P-01"));
    }

    #[test]
    fn digits_fill_the_hashes_wherever_they_are() {
        assert_eq!(format("####", 7), "0007");
        assert_eq!(format("P-##x##", 123), "P-01x23");
        assert_eq!(format("##", 1234), "1234", "more digits than hashes");
    }
}
