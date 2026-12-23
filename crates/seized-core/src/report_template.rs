//! Report templates (T5.25, ADR-0082; spec RPT-029, RPT-032, PRJ-013): a report's
//! settings stored in the project to generate it again, alone or with every other template
//! of the project.
//!
//! A template is what a new report asks for: the report type, start page and its
//! structure, a deviating form, the report settings (filter, sorting, page break, page
//! description, cable parts, device level), and whether project reports include it. Blocks
//! generated from a template name it ([`TEMPLATE_KEY`]), so generating it again replaces
//! exactly them. Templates are project objects, so they travel with the project's data.

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::identifier::Block;
use crate::object::{Document, Object, ObjectId};
use crate::report::ReportSettings;
use crate::value::Value;

pub const CLASS: &str = "report_template";
pub const NAME_KEY: &str = "report_template.name";
pub const TYPE_KEY: &str = "report_template.type";
/// The template's settings, as JSON.
pub const DATA_KEY: &str = "report_template.data";
/// On a report block: the template it was generated from.
pub const TEMPLATE_KEY: &str = "report.template";

/// A report template (RPT-029).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Template {
    pub name: String,
    pub report_type: String,
    /// The start page's name; empty appends after the last page.
    pub start: String,
    /// The start page's structure identifiers, by block key.
    pub structure: Vec<(String, String)>,
    /// A form deviating from the output settings'; empty: the type's.
    pub form: String,
    pub settings: ReportSettings,
    /// Project reports generate it (RPT-032).
    pub active: bool,
    /// RPT-030: the project's properties a project must meet for the template to apply;
    /// none, every project.
    pub project_filter: Option<crate::filter::Filter>,
    /// RPT-034: the project the report's data come from, by path; empty: this one.
    pub source_project: String,
}

impl Default for Template {
    fn default() -> Self {
        Template {
            name: String::new(),
            report_type: String::new(),
            start: String::new(),
            structure: Vec::new(),
            form: String::new(),
            settings: ReportSettings::default(),
            active: true,
            project_filter: None,
            source_project: String::new(),
        }
    }
}

impl Template {
    /// Whether the project of `doc` meets the template's project filter (RPT-030): a
    /// template whose filter it fails is inactive, generated neither alone nor with the
    /// project reports.
    pub fn applies(&self, doc: &Document, fmt: &crate::value::DisplayFormat) -> bool {
        let Some(f) = &self.project_filter else {
            return true;
        };
        doc.of_class(crate::props::class::PROJECT)
            .next()
            .is_some_and(|p| f.matches(p, fmt))
    }

    /// The start page's structure identifiers.
    pub fn structure(&self) -> Vec<(Block, String)> {
        self.structure
            .iter()
            .filter_map(|(k, v)| Some((Block::from_key(k)?, v.clone())))
            .collect()
    }

    pub fn set_structure(&mut self, s: &[(Block, String)]) {
        self.structure = s
            .iter()
            .filter(|(_, v)| !v.is_empty())
            .map(|(b, v)| (b.key().to_string(), v.clone()))
            .collect();
    }

    /// The template report block `b` was generated with (RPT-029: a template from a block):
    /// its type, start page, form when it updates with its own, and settings.
    pub fn of_block(b: &Object) -> Template {
        let own_form = matches!(b.get(crate::report::USE_FORM_KEY), Some(Value::Bool(true)));
        let mut t = Template {
            report_type: b.text(crate::report::TYPE_KEY).to_string(),
            start: b.text(crate::report::START_KEY).to_string(),
            form: if own_form {
                b.text(crate::report::FORM_KEY).to_string()
            } else {
                String::new()
            },
            settings: ReportSettings::of_block(b),
            source_project: crate::report::source_project_of(b).to_string(),
            ..Default::default()
        };
        t.set_structure(&crate::report::start_structure_of(b));
        t
    }

    /// The object storing the template in the project.
    pub fn object(&self, project: ObjectId) -> Object {
        let mut o = Object::new(CLASS);
        o.parent = Some(project);
        self.write(&mut o);
        o
    }

    fn write(&self, o: &mut Object) {
        let p = &mut o.props;
        p.insert_raw(NAME_KEY, 0, Value::Text(self.name.clone()));
        p.insert_raw(TYPE_KEY, 0, Value::Text(self.report_type.clone()));
        p.insert_raw(
            DATA_KEY,
            0,
            Value::Text(serde_json::to_string(self).expect("templates serialize")),
        );
    }

    /// The changes storing `self` on template object `id`; its type stays.
    pub fn changes(&self, id: ObjectId) -> Vec<Change> {
        let mut o = Object::new(CLASS);
        self.write(&mut o);
        o.props
            .iter()
            .filter(|(key, _, _)| *key != TYPE_KEY)
            .map(|(key, slot, value)| Change::SetProp {
                id,
                key: key.to_string(),
                slot,
                value: Some(value.clone()),
            })
            .collect()
    }

    /// The template stored on `o`.
    pub fn of(o: &Object) -> Option<Template> {
        (o.class == CLASS).then(|| serde_json::from_str(o.text(DATA_KEY)).ok())?
    }
}

/// The project's templates, by type and name.
pub fn templates(doc: &Document) -> Vec<(ObjectId, Template)> {
    let mut v: Vec<(ObjectId, Template)> = doc
        .of_class(CLASS)
        .filter_map(|o| Some((o.id, Template::of(o)?)))
        .collect();
    v.sort_by(|a, b| {
        (&a.1.report_type, crate::page::NaturalKey::new(&a.1.name))
            .cmp(&(&b.1.report_type, crate::page::NaturalKey::new(&b.1.name)))
    });
    v
}

/// The next free running-number name of a template of `report_type` (RPT-029: 0001, …).
pub fn next_name(doc: &Document, report_type: &str) -> String {
    let taken: Vec<String> = templates(doc)
        .into_iter()
        .filter(|(_, t)| t.report_type == report_type)
        .map(|(_, t)| t.name)
        .collect();
    (1..)
        .map(|n| format!("{n:04}"))
        .find(|n| !taken.contains(n))
        .expect("a free running number")
}

/// The template of `report_type` named `name`, if the project holds one (RPT-029: a second
/// template of that name asks whether to overwrite it).
pub fn find(doc: &Document, report_type: &str, name: &str) -> Option<ObjectId> {
    templates(doc)
        .into_iter()
        .find(|(_, t)| t.report_type == report_type && t.name == name)
        .map(|(id, _)| id)
}

/// The report blocks generated from a template of `report_type` (RPT-029: generating
/// replaces them).
pub fn blocks_of_type<'a>(doc: &'a Document, report_type: &str) -> Vec<&'a Object> {
    crate::report::report_blocks(doc)
        .into_iter()
        .filter(|b| {
            b.text(crate::report::TYPE_KEY) == report_type && !b.text(TEMPLATE_KEY).is_empty()
        })
        .collect()
}

/// The report blocks naming a template the project no longer holds (RPT-032: the app
/// offers to delete them).
pub fn orphans(doc: &Document) -> Vec<ObjectId> {
    let all = templates(doc);
    crate::report::report_blocks(doc)
        .into_iter()
        .filter(|b| {
            let name = b.text(TEMPLATE_KEY);
            !name.is_empty()
                && !all.iter().any(|(_, t)| {
                    t.name == name && t.report_type == b.text(crate::report::TYPE_KEY)
                })
        })
        .map(|b| b.id)
        .collect()
}

/// The report types project reports generate (RPT-032): those of the active templates, in
/// generation order `order` (RPT-020: [`crate::report::type_order`]).
pub fn active_types(
    doc: &Document,
    order: &[String],
    fmt: &crate::value::DisplayFormat,
) -> Vec<String> {
    let active: Vec<String> = templates(doc)
        .into_iter()
        .filter(|(_, t)| t.active && t.applies(doc, fmt))
        .map(|(_, t)| t.report_type)
        .collect();
    let mut out: Vec<String> = order
        .iter()
        .filter(|t| active.contains(t))
        .cloned()
        .collect();
    for t in active {
        if !out.contains(&t) {
            out.push(t);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::PropertyRegistry;

    fn fmt() -> crate::value::DisplayFormat {
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        crate::value::DisplayFormat::from_settings(&settings, crate::value::Lang::new("en"))
    }

    #[test]
    fn a_template_applies_only_to_projects_meeting_its_filter() {
        // RPT-030: a project not meeting the template's project filter makes it inactive.
        use crate::filter::{Criterion, Filter, Operator, Row};
        let (mut s, root) = project();
        let mut t = Template {
            name: "0001".into(),
            report_type: "parts_list".into(),
            project_filter: Some(Filter {
                rows: vec![Row::Criterion(Criterion::new(
                    "customer",
                    Operator::Equal,
                    "ACME",
                ))],
            }),
            ..Default::default()
        };
        let o = t.object(root);
        s.commit("t", vec![Change::Insert(o)]).unwrap();
        let order = vec!["parts_list".to_string()];
        assert!(!t.applies(&s.doc, &fmt()));
        assert!(active_types(&s.doc, &order, &fmt()).is_empty());
        s.commit_system(
            "customer",
            vec![Change::set(root, "customer", Value::Text("ACME".into()))],
        )
        .unwrap();
        assert!(t.applies(&s.doc, &fmt()));
        assert_eq!(active_types(&s.doc, &order, &fmt()), ["parts_list"]);
        t.project_filter = None;
        assert!(t.applies(&s.doc, &fmt()));
    }

    fn project() -> (Session, ObjectId) {
        let root = Object::new(crate::props::class::PROJECT);
        let id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("root", vec![Change::Insert(root)]).unwrap();
        (s, id)
    }

    #[test]
    fn templates_are_stored_named_by_running_number_and_found() {
        // RPT-029: running-number names per type; a template round-trips through its
        // object; blocks naming a template that is gone are orphans.
        let (mut s, root) = project();
        assert_eq!(next_name(&s.doc, "parts_list"), "0001");
        let mut t = Template {
            name: next_name(&s.doc, "parts_list"),
            report_type: "parts_list".into(),
            start: "=A1/10".into(),
            form: "Parts".into(),
            ..Default::default()
        };
        t.set_structure(&[(Block::FunctionalAssignment, "A1".into())]);
        let o = t.object(root);
        let id = o.id;
        s.commit("t", vec![Change::Insert(o)]).unwrap();
        assert_eq!(templates(&s.doc), [(id, t.clone())]);
        assert_eq!(next_name(&s.doc, "parts_list"), "0002");
        assert_eq!(next_name(&s.doc, "device_tag_list"), "0001");
        assert_eq!(find(&s.doc, "parts_list", "0001"), Some(id));
        assert_eq!(t.structure(), [(Block::FunctionalAssignment, "A1".into())]);
        // Changed in place.
        let mut inactive = t.clone();
        inactive.active = false;
        s.commit("off", inactive.changes(id)).unwrap();
        assert!(!templates(&s.doc)[0].1.active);
        let order: Vec<String> = crate::report::RESOLVED_TYPES
            .iter()
            .map(|t| t.to_string())
            .collect();
        assert!(active_types(&s.doc, &order, &fmt()).is_empty());
        // A block of a template that is gone.
        let mut b = Object::new(crate::report::BLOCK_CLASS);
        b.parent = Some(root);
        b.props
            .insert_raw(crate::report::TYPE_KEY, 0, Value::Text("parts_list".into()));
        b.props
            .insert_raw(TEMPLATE_KEY, 0, Value::Text("0007".into()));
        let block = b.id;
        s.commit("b", vec![Change::Insert(b)]).unwrap();
        assert_eq!(orphans(&s.doc), [block]);
        assert_eq!(blocks_of_type(&s.doc, "parts_list").len(), 1);
    }
}
