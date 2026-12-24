//! The configurator's finder, view filter and notes (T11.15; spec ECC-028, ECC-032,
//! ECC-033, ECC-034): searching model objects by name, unit and comment (plain or a regular
//! expression), the five-column CSV export, the subtractive view filter, the defining class
//! of a value shown elsewhere, and notes attached to objects.
//!
//! Regular expressions are Perl style with look-around and back references (`fancy-regex`),
//! as in the form pages' validators.

use crate::command::Change;
use crate::config_component as cc;
use crate::config_model as cm;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// The kinds of model object the finder and the view filter know.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Unit,
    /// A mechatronic component of a library.
    Class,
    /// A component of a discipline: a schematic page, a text, a 3D body.
    Discipline,
    Interface,
    Parameter,
    Placeholder,
    Installed,
    Component,
    Note,
}

impl Kind {
    pub const ALL: [Kind; 9] = [
        Kind::Unit,
        Kind::Class,
        Kind::Discipline,
        Kind::Interface,
        Kind::Parameter,
        Kind::Placeholder,
        Kind::Installed,
        Kind::Component,
        Kind::Note,
    ];

    pub fn of(doc: &Document, o: &Object) -> Option<Kind> {
        Some(match o.class.as_str() {
            cm::UNIT_CLASS => Kind::Unit,
            cc::CLASS_CLASS if cc::is_interface(o) => Kind::Interface,
            cc::CLASS_CLASS if cc::is_a(doc, o, cc::MECHATRONIC) => Kind::Class,
            cc::CLASS_CLASS => Kind::Discipline,
            cc::PARAMETER_CLASS | crate::config_param_def::DEF_CLASS => Kind::Parameter,
            cc::PLACEHOLDER_CLASS => Kind::Placeholder,
            cc::INSTALLED_CLASS => Kind::Installed,
            cc::INSTANCE_CLASS => Kind::Component,
            NOTE_CLASS => Kind::Note,
            _ => return None,
        })
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Unit => "Unit",
            Kind::Class => "Mechatronic component",
            Kind::Discipline => "Discipline component",
            Kind::Interface => "Interface",
            Kind::Parameter => "Parameter",
            Kind::Placeholder => "Placeholder",
            Kind::Installed => "Installed component",
            Kind::Component => "Project component",
            Kind::Note => "Note",
        }
    }
}

/// Text searched for (ECC-034, ECM-019): plain or a regular expression, with or without
/// case; empty text matches everything.
#[derive(Debug, Clone)]
pub struct Pattern {
    re: Option<fancy_regex::Regex>,
    regex: bool,
}

impl Pattern {
    pub fn new(text: &str, case_sensitive: bool, regex: bool) -> Result<Pattern, String> {
        if text.trim().is_empty() {
            return Ok(Pattern { re: None, regex });
        }
        let source = if regex {
            text.to_string()
        } else {
            regex::escape(text)
        };
        let re = fancy_regex::RegexBuilder::new(&source)
            .case_insensitive(!case_sensitive)
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Pattern {
            re: Some(re),
            regex,
        })
    }

    pub fn is_match(&self, s: &str) -> bool {
        // An expression that goes back too often matches nothing.
        self.re
            .as_ref()
            .is_none_or(|r| r.is_match(s).unwrap_or(false))
    }

    /// `s` with every match replaced by `with`; a regular expression's `with` may name its
    /// groups (`$1`), plain text is put in as it is.
    pub fn replace(&self, s: &str, with: &str) -> String {
        match &self.re {
            None => s.to_string(),
            Some(r) if self.regex => r.replace_all(s, with).into_owned(),
            Some(r) => r.replace_all(s, fancy_regex::NoExpand(with)).into_owned(),
        }
    }
}

/// What the finder searches for (ECC-034).
#[derive(Debug, Clone, Default)]
pub struct Query {
    pub text: String,
    pub case_sensitive: bool,
    pub regex: bool,
    /// Which fields are searched; none means the name only.
    pub in_unit: bool,
    pub in_comment: bool,
}

/// A finder result: the five columns of the list and the export (ECC-034).
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: ObjectId,
    pub kind: Kind,
    pub name: String,
    /// The absolute path of what holds it.
    pub unit: String,
    pub comment: String,
    pub ty: String,
    /// The type plus its content form, e.g. `Parameter (String)`.
    pub meta: String,
}

fn row(doc: &Document, o: &Object, kind: Kind) -> Row {
    let ty = match kind {
        Kind::Component | Kind::Installed => o.text(cc::OF_KEY).to_string(),
        Kind::Class | Kind::Discipline | Kind::Interface => o.text(cc::SUPER_KEY).to_string(),
        Kind::Parameter => cc::param_type(doc, o),
        Kind::Placeholder => o.text(cc::TYPE_KEY).to_string(),
        Kind::Unit | Kind::Note => String::new(),
    };
    let meta = if ty.is_empty() {
        kind.label().to_string()
    } else {
        format!("{} ({ty})", kind.label())
    };
    Row {
        id: o.id,
        kind,
        name: cm::name(o).to_string(),
        unit: o
            .parent
            .map(|p| cm::absolute_name(doc, p))
            .unwrap_or_default(),
        comment: o.text(cm::COMMENT_KEY).to_string(),
        ty,
        meta,
    }
}

/// The objects of the kinds `kinds` (none: every kind) within assembly `scope` (or the whole
/// model) that match `q` (ECC-034, ECM-019); empty criteria list them all; sorted by name.
pub fn find(
    doc: &Document,
    scope: Option<ObjectId>,
    kinds: &[Kind],
    q: &Query,
) -> Result<Vec<Row>, String> {
    let pattern = Pattern::new(&q.text, q.case_sensitive, q.regex)?;
    let matcher = |s: &str| pattern.is_match(s);
    let mut out: Vec<Row> = doc
        .iter()
        .filter_map(|o| Kind::of(doc, o).map(|k| (o, k)))
        .filter(|(_, k)| kinds.is_empty() || kinds.contains(k))
        .filter(|(o, _)| {
            scope.is_none_or(|s| cm::assembly_of(doc, o.id).is_some_and(|a| a.id == s))
        })
        .map(|(o, k)| row(doc, o, k))
        .filter(|r| {
            matcher(&r.name)
                || (q.in_unit && matcher(&r.unit))
                || (q.in_comment && matcher(&r.comment))
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name).then(a.unit.cmp(&b.unit)));
    Ok(out)
}

fn csv_field(s: &str) -> String {
    if s.contains([';', '"', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// The finder's export (ECC-034): the five columns, semicolon-separated, with headings when
/// asked.
pub fn to_csv(rows: &[Row], headings: bool) -> String {
    let mut out = String::new();
    if headings {
        out.push_str("Name;Unit;Comment;Type;Meta type\n");
    }
    for r in rows {
        let fields = [&r.name, &r.unit, &r.comment, &r.ty, &r.meta];
        out.push_str(
            &fields
                .iter()
                .map(|f| csv_field(f))
                .collect::<Vec<_>>()
                .join(";"),
        );
        out.push('\n');
    }
    out
}

/// The view filter (ECC-033): subtractive, switchable; it hides kinds of object, objects of
/// the given types (classes and components of a class or a subclass) and, as the project
/// catalog's option, disabled components.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Filter {
    pub on: bool,
    pub kinds: Vec<Kind>,
    /// Absolute class names.
    pub types: Vec<String>,
    pub disabled: bool,
}

impl Filter {
    /// Whether the filter hides object `id`.
    pub fn hides(&self, doc: &Document, id: ObjectId) -> bool {
        if !self.on {
            return false;
        }
        let Some(o) = doc.get(id) else { return false };
        if Kind::of(doc, o).is_some_and(|k| self.kinds.contains(&k)) {
            return true;
        }
        let class = match o.class.as_str() {
            cc::CLASS_CLASS => Some(o),
            cc::INSTANCE_CLASS => cc::class_named(doc, o.text(cc::OF_KEY)),
            _ => None,
        };
        if let Some(c) = class
            && self.types.iter().any(|t| cc::is_a(doc, c, t))
        {
            return true;
        }
        self.disabled && o.class == cc::INSTANCE_CLASS && !cc::is_enabled(doc, id).0
    }
}

/// The class defining the value instance `instance` shows for `name` (ECC-032): where its
/// formula comes from, none when the project component holds its own value or formula.
pub fn defining_class(doc: &Document, instance: ObjectId, name: &str) -> Option<ObjectId> {
    if crate::config_param_def::has_project_value(doc, instance, name) {
        return None;
    }
    let i = doc.get(instance)?;
    let class = cc::class_named(doc, i.text(cc::OF_KEY))?;
    cc::parameters(doc, class)
        .into_iter()
        .find(|p| cm::name(p) == name)
        .and_then(|p| p.parent)
}

pub const NOTE_CLASS: &str = "config_note";
/// A text note's content.
pub const NOTE_TEXT_KEY: &str = "config_note.text";
/// A document note's file (opened with the system's application).
pub const NOTE_FILE_KEY: &str = "config_note.file";

/// A new note `name` on object `owner` (ECC-028): text, or a document file when `file` is
/// given.
pub fn add_note(
    doc: &Document,
    owner: ObjectId,
    name: &str,
    file: Option<&str>,
) -> Result<(ObjectId, Change), String> {
    doc.get(owner).ok_or("No such object")?;
    let name = name.trim();
    cm::check_name(name)?;
    if doc
        .children(owner)
        .any(|o| o.class == NOTE_CLASS && cm::name(o) == name)
    {
        return Err(format!("There is a note named {name} here already"));
    }
    let mut o = Object::new(NOTE_CLASS);
    o.parent = Some(owner);
    o.props
        .insert_raw(cm::NAME_KEY, 0, Value::Text(name.into()));
    let (key, text) = match file {
        Some(f) => (NOTE_FILE_KEY, f.to_string()),
        None => (NOTE_TEXT_KEY, String::new()),
    };
    o.props.insert_raw(key, 0, Value::Text(text));
    Ok((o.id, Change::Insert(o)))
}

/// The notes on `owner`, by name.
pub fn notes(doc: &Document, owner: ObjectId) -> Vec<&Object> {
    let mut v: Vec<&Object> = doc
        .children(owner)
        .filter(|o| o.class == NOTE_CLASS)
        .collect();
    v.sort_by(|a, b| cm::name(a).cmp(cm::name(b)));
    v
}

/// Sets text note `id`'s content.
pub fn set_note_text(id: ObjectId, text: &str) -> Change {
    Change::set(id, NOTE_TEXT_KEY, Value::Text(text.into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;

    fn fixture() -> (Document, ObjectId) {
        let mut doc = Document::new();
        doc.insert(cm::new_model());
        let cs = crate::config_examples::feeder(&doc).unwrap();
        apply_raw(&mut doc, cs);
        let lib = cm::assemblies(&doc, cm::AssemblyKind::Library)
            .into_iter()
            .find(|a| cm::name(a) == crate::config_examples::MECHATRONIC)
            .unwrap()
            .id;
        (doc, lib)
    }

    #[test]
    fn the_finder_searches_and_exports_five_columns() {
        // ECC-034 AC.
        let (doc, lib) = fixture();
        let q = Query {
            text: "^Position.*(Optical|Inductive)$".into(),
            regex: true,
            ..Query::default()
        };
        let rows = find(&doc, Some(lib), &[Kind::Class], &q).unwrap();
        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["PositionSensorInductive", "PositionSensorOptical"]);
        assert_eq!(rows[0].unit, "T_Mechatronic.Sensors");
        assert!(rows[0].meta.starts_with("Mechatronic component ("));
        let csv = to_csv(&rows, true);
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines[0], "Name;Unit;Comment;Type;Meta type");
        assert!(lines.iter().all(|l| l.split(';').count() == 5), "{csv}");
        // Plain, case-insensitive; an invalid expression is an error; empty lists all.
        let plain = Query {
            text: "axis".into(),
            ..Query::default()
        };
        assert_eq!(
            find(&doc, Some(lib), &[Kind::Class], &plain).unwrap().len(),
            1
        );
        let bad = Query {
            text: "(".into(),
            regex: true,
            ..Query::default()
        };
        assert!(find(&doc, None, &[], &bad).is_err());
        assert!(
            find(&doc, Some(lib), &[Kind::Class], &Query::default())
                .unwrap()
                .len()
                > 10
        );
    }

    #[test]
    fn the_view_filter_hides_and_restores() {
        // ECC-033 AC.
        let (doc, _) = fixture();
        let sensor = cc::class_named(&doc, "T_Mechatronic.Sensors.PositionSensorOptical")
            .unwrap()
            .id;
        let mut f = Filter {
            on: true,
            types: vec!["T_Mechatronic.Sensors.PositionSensor".into()],
            ..Filter::default()
        };
        assert!(f.hides(&doc, sensor), "a subclass of the excluded type");
        f.on = false;
        assert!(!f.hides(&doc, sensor), "switched off, restored");
        f.on = true;
        f.types.clear();
        f.kinds.push(Kind::Class);
        assert!(f.hides(&doc, sensor));
    }

    #[test]
    fn notes_and_the_defining_class() {
        // ECC-028 AC, ECC-032 (the target of Alt+click).
        let (mut doc, lib) = fixture();
        let (p, cs) = cm::add_assembly(
            &doc,
            cm::AssemblyKind::Project,
            "P",
            &[
                crate::config_examples::ARCHITECTURE.into(),
                crate::config_examples::MECHATRONIC.into(),
            ],
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let root = cm::mechatronic_root_of(&doc, p).unwrap();
        let feeder = crate::config_examples::class_name(&doc, "Feeder").unwrap();
        let (f1, cs) = cc::instantiate(&doc, root, &feeder, "F1", None).unwrap();
        apply_raw(&mut doc, cs);
        let class = cc::class_named(&doc, &feeder).unwrap().id;
        assert_eq!(
            defining_class(&doc, f1, crate::config_examples::INSPECT_OPTION),
            Some(class)
        );
        let (n, c) = add_note(&doc, f1, "Commissioning", None).unwrap();
        apply_raw(&mut doc, vec![c]);
        apply_raw(&mut doc, vec![set_note_text(n, "Check the gripper")]);
        assert_eq!(notes(&doc, f1)[0].text(NOTE_TEXT_KEY), "Check the gripper");
        assert!(add_note(&doc, f1, "Commissioning", None).is_err());
        let (d, c) = add_note(&doc, lib, "Manual", Some("manual.odt")).unwrap();
        apply_raw(&mut doc, vec![c]);
        assert_eq!(doc.get(d).unwrap().text(NOTE_FILE_KEY), "manual.odt");
    }
}
