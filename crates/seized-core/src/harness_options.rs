//! Electrical options and configurations (T10.31; spec HPRJ-021, HPRJ-022, HPRJ-023): the
//! project's electrical options (name, description), each variant's electrical
//! configurations (unique name, the options they combine, number, description), both also
//! pasted as tab- or semicolon-separated rows; electrical objects of 3D documents naming the
//! options they belong to; and a 3D document's chosen configuration, which shows only the
//! objects with one of its options or with none.

use crate::command::Change;
use crate::harness_project as hpj;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

pub const OPTION_CLASS: &str = "harness_electrical_option";
pub const CONFIGURATION_CLASS: &str = "harness_configuration";
pub const NAME_KEY: &str = "harness_option.name";
pub const DESCRIPTION_KEY: &str = "harness_option.description";
/// A configuration's options, by name, one per line.
pub const OPTIONS_KEY: &str = "harness_configuration.options";
pub const NUMBER_KEY: &str = "harness_configuration.number";
/// An electrical object's options, by name, one per line (HPRJ-021: the Electrical options
/// field of the Advanced properties).
pub const OBJECT_OPTIONS_KEY: &str = "harness.electrical_options";
/// The configuration a 3D document shows, by name; none: "Not specified", everything.
pub const SELECTED_KEY: &str = "harness_document.configuration";

/// The text the selector shows for no configuration.
pub const NOT_SPECIFIED: &str = "Not specified";

fn lines(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(String::from)
        .collect()
}

fn by_name(mut v: Vec<&Object>) -> Vec<&Object> {
    v.sort_by(|a, b| a.text(NAME_KEY).cmp(b.text(NAME_KEY)));
    v
}

/// The project's electrical options, by name.
pub fn options(doc: &Document) -> Vec<&Object> {
    by_name(doc.of_class(OPTION_CLASS).collect())
}

/// Variant `variant`'s electrical configurations, by name.
pub fn configurations(doc: &Document, variant: ObjectId) -> Vec<&Object> {
    by_name(
        doc.children(variant)
            .filter(|o| o.class == CONFIGURATION_CLASS)
            .collect(),
    )
}

/// A configuration's options.
pub fn configuration_options(o: &Object) -> Vec<String> {
    lines(o.text(OPTIONS_KEY))
}

/// An electrical object's options.
pub fn object_options(o: &Object) -> Vec<String> {
    lines(o.text(OBJECT_OPTIONS_KEY))
}

fn project_root(doc: &Document) -> Result<ObjectId, String> {
    doc.of_class(crate::props::class::PROJECT)
        .find(|o| o.parent.is_none())
        .map(|o| o.id)
        .ok_or_else(|| "No project".into())
}

/// The changes adding option `name` (HPRJ-021): names are unique.
pub fn add_option(
    doc: &Document,
    name: &str,
    description: &str,
) -> Result<(ObjectId, Change), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("An electrical option needs a name".into());
    }
    if options(doc).iter().any(|o| o.text(NAME_KEY) == name) {
        return Err(format!("There is already an option named {name}"));
    }
    let mut o = Object::new(OPTION_CLASS);
    o.parent = Some(project_root(doc)?);
    o.props.insert_raw(NAME_KEY, 0, Value::Text(name.into()));
    o.props
        .insert_raw(DESCRIPTION_KEY, 0, Value::Text(description.trim().into()));
    Ok((o.id, Change::Insert(o)))
}

/// Rows of pasted text (HPRJ-021, HPRJ-022): tab- or semicolon-separated cells, blank rows
/// skipped.
fn rows(text: &str) -> Vec<Vec<String>> {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let sep = if l.contains('\t') { '\t' } else { ';' };
            l.split(sep).map(|c| c.trim().to_string()).collect()
        })
        .collect()
}

/// Options pasted (HPRJ-021): one per row, name then description; further columns are
/// ignored, as are rows naming an existing option.
pub fn paste_options(doc: &Document, text: &str) -> Result<Vec<Change>, String> {
    let mut out = Vec::new();
    let mut taken: Vec<String> = options(doc)
        .iter()
        .map(|o| o.text(NAME_KEY).to_string())
        .collect();
    for r in rows(text) {
        let name = r[0].clone();
        if name.is_empty() || taken.contains(&name) {
            continue;
        }
        let (_, c) = add_option(doc, &name, r.get(1).map_or("", String::as_str))?;
        taken.push(name);
        out.push(c);
    }
    Ok(out)
}

/// A configuration's data (HPRJ-022).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Configuration {
    pub name: String,
    pub options: Vec<String>,
    pub number: String,
    pub description: String,
}

/// The change adding configuration `c` to variant `variant` (HPRJ-022): a unique name in
/// the variant, options of the project.
pub fn add_configuration(
    doc: &Document,
    variant: ObjectId,
    c: &Configuration,
) -> Result<(ObjectId, Change), String> {
    doc.get(variant)
        .filter(|o| o.class == hpj::VARIANT_CLASS)
        .ok_or("No such variant")?;
    let name = c.name.trim();
    if name.is_empty() {
        return Err("A configuration needs a name".into());
    }
    if configurations(doc, variant)
        .iter()
        .any(|o| o.text(NAME_KEY) == name)
    {
        return Err(format!(
            "The variant has a configuration named {name} already"
        ));
    }
    let known: Vec<&str> = options(doc).iter().map(|o| o.text(NAME_KEY)).collect();
    if let Some(x) = c.options.iter().find(|x| !known.contains(&x.as_str())) {
        return Err(format!("There is no electrical option {x}"));
    }
    let mut o = Object::new(CONFIGURATION_CLASS);
    o.parent = Some(variant);
    for (k, v) in [
        (NAME_KEY, name.to_string()),
        (OPTIONS_KEY, c.options.join("\n")),
        (NUMBER_KEY, c.number.trim().to_string()),
        (DESCRIPTION_KEY, c.description.trim().to_string()),
    ] {
        o.props.insert_raw(k, 0, Value::Text(v));
    }
    Ok((o.id, Change::Insert(o)))
}

/// Configurations pasted into variant `variant` (HPRJ-022): per row the name, then one
/// column per option of the project in name order (marked by `x`, `1`, `yes` or `true`),
/// then the number and the description; further columns are ignored.
pub fn paste_configurations(
    doc: &Document,
    variant: ObjectId,
    text: &str,
) -> Result<Vec<Change>, String> {
    let names: Vec<String> = options(doc)
        .iter()
        .map(|o| o.text(NAME_KEY).to_string())
        .collect();
    let mut out = Vec::new();
    let mut added: Vec<String> = Vec::new();
    for r in rows(text) {
        let cell = |k: usize| r.get(k).map_or("", String::as_str);
        let ticked =
            |k: usize| matches!(cell(k).to_lowercase().as_str(), "x" | "1" | "yes" | "true");
        let c = Configuration {
            name: cell(0).to_string(),
            options: names
                .iter()
                .enumerate()
                .filter(|(k, _)| ticked(k + 1))
                .map(|(_, n)| n.clone())
                .collect(),
            number: cell(names.len() + 1).to_string(),
            description: cell(names.len() + 2).to_string(),
        };
        if c.name.is_empty() || added.contains(&c.name) {
            continue;
        }
        let (_, ch) = add_configuration(doc, variant, &c)?;
        added.push(c.name);
        out.push(ch);
    }
    Ok(out)
}

/// The changes giving electrical object `id` the options `names` (HPRJ-021), and with it,
/// where the document says so, what runs through it when it is a bundle (HDOC-074).
pub fn set_object_options(
    doc: &Document,
    id: ObjectId,
    names: &[String],
) -> Result<Vec<Change>, String> {
    use crate::harness_doc_prefs as prefs;
    let o = doc.get(id).ok_or("No such object")?;
    let known: Vec<&str> = options(doc).iter().map(|o| o.text(NAME_KEY)).collect();
    if let Some(x) = names.iter().find(|x| !known.contains(&x.as_str())) {
        return Err(format!("There is no electrical option {x}"));
    }
    let mut ids = vec![id];
    if let Some(d) = o.parent.filter(|d| {
        doc.get(*d)
            .is_some_and(|d| prefs::on(d, prefs::PROPAGATE_OPTIONS_KEY))
    }) {
        // A bundle in a bundle passes them on; nothing runs through itself, however often
        // two bundles meet.
        let mut k = 0;
        while let Some(next) = ids.get(k).copied() {
            for c in crate::harness_routing::content(doc, d, next) {
                if !ids.contains(&c) {
                    ids.push(c);
                }
            }
            k += 1;
        }
    }
    let text = names.join("\n");
    Ok(ids
        .into_iter()
        .map(|id| Change::set(id, OBJECT_OPTIONS_KEY, Value::Text(text.clone())))
        .collect())
}

/// The configuration 3D document `document` shows (HPRJ-023), none for "Not specified".
pub fn selected<'a>(doc: &'a Document, document: &Object) -> Option<&'a Object> {
    let name = document.text(SELECTED_KEY);
    if name.is_empty() {
        return None;
    }
    let variant = document.parent?;
    configurations(doc, variant)
        .into_iter()
        .find(|c| c.text(NAME_KEY) == name)
}

/// The change choosing configuration `name` for 3D document `document` (empty: "Not
/// specified").
pub fn select(doc: &Document, document: ObjectId, name: &str) -> Result<Change, String> {
    let d = doc.get(document).ok_or("No such document")?;
    if !name.is_empty() {
        let variant = d.parent.ok_or("The document belongs to no variant")?;
        if !configurations(doc, variant)
            .iter()
            .any(|c| c.text(NAME_KEY) == name)
        {
            return Err(format!("The variant has no configuration {name}"));
        }
    }
    Ok(Change::set(
        document,
        SELECTED_KEY,
        Value::Text(name.into()),
    ))
}

/// Whether object `o` shows under configuration `config` (HPRJ-023): always without a
/// configuration or without options of its own, else when one of its options is among the
/// configuration's.
pub fn shown(o: &Object, config: Option<&Object>) -> bool {
    let Some(c) = config else { return true };
    let mine = object_options(o);
    if mine.is_empty() {
        return true;
    }
    let theirs = configuration_options(c);
    mine.iter().any(|x| theirs.contains(x))
}

/// Whether 3D document `document`'s chosen configuration hides object `o` (HPRJ-023: in the
/// working window and the tree view).
pub fn filtered_out(doc: &Document, document: ObjectId, o: &Object) -> bool {
    doc.get(document)
        .and_then(|d| selected(doc, d))
        .is_some_and(|c| !shown(o, Some(c)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::PropertyRegistry;

    fn project() -> (Session, ObjectId, ObjectId) {
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let p = Object::new(crate::props::class::PROJECT);
        let pid = p.id;
        s.commit_system("project", vec![Change::Insert(p)]).unwrap();
        let (v, cs) = hpj::add_variant(&s.doc, "Sedan", "ada", 1).unwrap();
        s.commit("variant", cs).unwrap();
        let _ = pid;
        let (d, c) = hpj::add_document(&s.doc, v, hpj::DocKind::Workspace, "W1", "ada", 1).unwrap();
        s.commit("document", vec![c]).unwrap();
        (s, v, d)
    }

    #[test]
    fn three_pasted_rows_give_three_options() {
        let (mut s, _, _) = project();
        // T10.31 AC (HPRJ-021): extra columns are ignored, a repeated name too.
        let cs = paste_options(
            &s.doc,
            "ABS;Anti-lock brakes;ignored\nAC;Air conditioning\nRadio\tSound system\nABS;again\n",
        )
        .unwrap();
        s.commit("paste", cs).unwrap();
        let names: Vec<&str> = options(&s.doc).iter().map(|o| o.text(NAME_KEY)).collect();
        assert_eq!(names, ["ABS", "AC", "Radio"]);
        assert_eq!(options(&s.doc)[0].text(DESCRIPTION_KEY), "Anti-lock brakes");
        assert!(add_option(&s.doc, "AC", "").is_err());
    }

    #[test]
    fn a_configuration_filters_a_3d_document() {
        let (mut s, v, d) = project();
        let cs = paste_options(&s.doc, "ABS\nAC\nRadio\n").unwrap();
        s.commit("options", cs).unwrap();
        // T10.31 AC (HPRJ-022): a configuration with two options is offered.
        let cs = paste_configurations(&s.doc, v, "Basic;x;;;B-1;Entry level\nFull;x;x;x;F-1;All\n")
            .unwrap();
        s.commit("configurations", cs).unwrap();
        let configs = configurations(&s.doc, v);
        assert_eq!(configs.len(), 2);
        assert_eq!(configuration_options(configs[0]), ["ABS"]);
        assert_eq!(configs[0].text(NUMBER_KEY), "B-1");
        let (_, c) = add_configuration(
            &s.doc,
            v,
            &Configuration {
                name: "Comfort".into(),
                options: vec!["ABS".into(), "AC".into()],
                ..Configuration::default()
            },
        )
        .unwrap();
        s.commit("comfort", vec![c]).unwrap();
        assert!(
            configurations(&s.doc, v)
                .iter()
                .any(|c| c.text(NAME_KEY) == "Comfort")
        );
        // Objects tagged with options.
        let mut ids = Vec::new();
        for tags in [vec!["AC"], vec!["ABS", "Radio"], vec![]] {
            let mut o = Object::new(crate::harness_doc::PLACEMENT_CLASS);
            o.parent = Some(d);
            let id = o.id;
            s.commit("object", vec![Change::Insert(o)]).unwrap();
            let names: Vec<String> = tags.into_iter().map(String::from).collect();
            let cs = set_object_options(&s.doc, id, &names).unwrap();
            s.commit("options", cs).unwrap();
            ids.push(id);
        }
        assert!(set_object_options(&s.doc, ids[0], &["Nav".into()]).is_err());
        let visible = |s: &Session| -> Vec<bool> {
            let document = s.doc.get(d).unwrap();
            let config = selected(&s.doc, document);
            ids.iter()
                .map(|id| shown(s.doc.get(*id).unwrap(), config))
                .collect()
        };
        // T10.31 AC (HPRJ-023): "Basic" lacks AC: the object tagged only AC hides.
        let c = select(&s.doc, d, "Basic").unwrap();
        s.commit("select", vec![c]).unwrap();
        assert_eq!(visible(&s), [false, true, true]);
        // The tree view leaves the hidden one out too.
        let rows: Vec<ObjectId> = crate::harness_doc::tree(&s.doc, d)
            .into_iter()
            .flat_map(|g| g.rows)
            .collect();
        assert!(!rows.contains(&ids[0]) && rows.contains(&ids[1]));
        // "Not specified" shows them all again.
        let c = select(&s.doc, d, "").unwrap();
        s.commit("select", vec![c]).unwrap();
        assert_eq!(visible(&s), [true, true, true]);
        assert!(select(&s.doc, d, "Missing").is_err());
    }
}
