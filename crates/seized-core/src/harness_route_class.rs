//! Electrical-class-based routing (T10.40; spec HPRJ-058): the electrical classes of a path
//! occurrence (its library part's class and those added to the occurrence) and an
//! organizer's routing filter, an allow-list or a deny-list of classes. Auto routing honours
//! the filter; manual routing overrides it.

use crate::command::Change;
use crate::harness_doc as hd;
use crate::harness_paths as hpa;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// The classes added to a path occurrence, one per line (HPRJ-058).
pub const CLASSES_KEY: &str = "harness_path.electrical_classes";
/// An organizer's routing filter: the classes, one per line.
pub const FILTER_KEY: &str = "harness_path.class_filter";
/// Whether the filter allows only its classes (`allow`) or keeps them out (`deny`).
pub const FILTER_MODE_KEY: &str = "harness_path.class_filter_mode";

/// A path occurrence's separation code (HWS-038): paths routed through one bundle carry the
/// same one, empty codes aside.
pub const SEPARATION_KEY: &str = "harness_path.separation_code";

/// How an organizer's filter reads its classes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// Only paths of a listed class route through it.
    Allow,
    /// Paths of a listed class do not route through it.
    #[default]
    Deny,
}

impl Mode {
    pub const ALL: [Mode; 2] = [Mode::Allow, Mode::Deny];

    pub fn key(self) -> &'static str {
        match self {
            Mode::Allow => "allow",
            Mode::Deny => "deny",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Mode::Allow => "Allow list",
            Mode::Deny => "Deny list",
        }
    }

    fn of(o: &Object) -> Mode {
        match o.text(FILTER_MODE_KEY) {
            "allow" => Mode::Allow,
            _ => Mode::Deny,
        }
    }
}

fn lines(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for l in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if !out.iter().any(|x| x.eq_ignore_ascii_case(l)) {
            out.push(l.to_string());
        }
    }
    out
}

/// The electrical classes of path occurrence `o` (HPRJ-058): its library part's class, then
/// those added to the occurrence, each once (any case).
pub fn classes(doc: &Document, o: &Object) -> Vec<String> {
    let from_part =
        crate::part_reference::stored(doc, o.text(hpa::PART_KEY), o.text(hpa::VARIANT_KEY))
            .map(|p| {
                p.text(crate::harness_pins::ELECTRICAL_CLASS_KEY)
                    .to_string()
            })
            .unwrap_or_default();
    lines(&format!("{from_part}\n{}", o.text(CLASSES_KEY)))
}

/// Organizer `organizer`'s routing filter: its mode and classes.
pub fn filter(organizer: &Object) -> (Mode, Vec<String>) {
    (Mode::of(organizer), lines(organizer.text(FILTER_KEY)))
}

/// Whether auto routing may take path `inner` through organizer `organizer` (HPRJ-058): an
/// empty filter admits everything; an allow-list admits a path with one of its classes; a
/// deny-list admits a path with none of them.
pub fn admits(doc: &Document, organizer: &Object, inner: &Object) -> bool {
    let (mode, listed) = filter(organizer);
    if listed.is_empty() {
        return true;
    }
    let has = classes(doc, inner)
        .iter()
        .any(|c| listed.iter().any(|l| l.eq_ignore_ascii_case(c)));
    match mode {
        Mode::Allow => has,
        Mode::Deny => !has,
    }
}

/// The change giving path occurrence `id` the added classes `added`.
pub fn set_classes(id: ObjectId, added: &[String]) -> Change {
    Change::set(
        id,
        CLASSES_KEY,
        Value::Text(lines(&added.join("\n")).join("\n")),
    )
}

/// The changes giving organizer `id` filter `mode` over `listed`.
pub fn set_filter(id: ObjectId, mode: Mode, listed: &[String]) -> Vec<Change> {
    vec![
        Change::set(id, FILTER_MODE_KEY, Value::Text(mode.key().into())),
        Change::set(
            id,
            FILTER_KEY,
            Value::Text(lines(&listed.join("\n")).join("\n")),
        ),
    ]
}

/// The classes in use in document `document`, sorted: what the filter field offers.
pub fn known(doc: &Document, document: ObjectId) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for o in doc.children(document).filter(|o| o.class == hd::PATH_CLASS) {
        all.extend(classes(doc, o));
        all.extend(filter(o).1);
    }
    let mut out = lines(&all.join("\n"));
    out.sort_by_key(|c| c.to_lowercase());
    out
}
