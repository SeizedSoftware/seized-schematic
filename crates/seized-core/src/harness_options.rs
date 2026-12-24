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

/// The first free name of the form `<prefix> <number>` among `taken`: "Function 1" for an
/// option not named yet (HPRJ-022: the column's default header), "Configuration 1" likewise.
fn free_name(prefix: &str, taken: &[&Object]) -> String {
    (1..)
        .map(|n| format!("{prefix} {n}"))
        .find(|n| taken.iter().all(|o| o.text(NAME_KEY) != n))
        .unwrap_or_default()
}

/// The name a new option starts with.
pub fn new_option_name(doc: &Document) -> String {
    free_name("Function", &options(doc))
}

/// The name a new configuration of `variant` starts with.
pub fn new_configuration_name(doc: &Document, variant: ObjectId) -> String {
    free_name("Configuration", &configurations(doc, variant))
}

/// Every list of option names in the project with `from` replaced by `to`, or left out
/// without one: options are referred to by their names.
fn renamed_everywhere(doc: &Document, from: &str, to: Option<&str>) -> Vec<Change> {
    let mut out = Vec::new();
    for o in doc.iter() {
        let key = if o.class == CONFIGURATION_CLASS {
            OPTIONS_KEY
        } else {
            OBJECT_OPTIONS_KEY
        };
        let names = lines(o.text(key));
        if names.iter().any(|n| n == from) {
            let names: Vec<&str> = (names.iter())
                .filter_map(|n| if n == from { to } else { Some(n) })
                .collect();
            out.push(Change::set(o.id, key, Value::Text(names.join("\n"))));
        }
    }
    out
}

/// The changes giving option `id` a name and a description (HPRJ-021). The configurations
/// and objects that have it follow the name.
pub fn edit_option(
    doc: &Document,
    id: ObjectId,
    name: &str,
    description: &str,
) -> Result<Vec<Change>, String> {
    let o = doc.get(id).ok_or("No such electrical option")?;
    let (name, old) = (name.trim(), o.text(NAME_KEY));
    if name.is_empty() {
        return Err("An electrical option needs a name".into());
    }
    if options(doc)
        .iter()
        .any(|x| x.id != id && x.text(NAME_KEY) == name)
    {
        return Err(format!("There is already an option named {name}"));
    }
    let mut out = vec![Change::set(
        id,
        DESCRIPTION_KEY,
        Value::Text(description.trim().into()),
    )];
    if name != old {
        out.push(Change::set(id, NAME_KEY, Value::Text(name.into())));
        out.extend(renamed_everywhere(doc, old, Some(name)));
    }
    Ok(out)
}

/// The changes deleting option `id`: configurations and objects lose it.
pub fn delete_option(doc: &Document, id: ObjectId) -> Vec<Change> {
    let mut out = doc.get(id).map_or_else(Vec::new, |o| {
        renamed_everywhere(doc, o.text(NAME_KEY), None)
    });
    out.extend(crate::command::remove_subtree(doc, id));
    out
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

impl Configuration {
    /// What configuration object `o` holds.
    pub fn of(o: &Object) -> Self {
        Configuration {
            name: o.text(NAME_KEY).into(),
            options: configuration_options(o),
            number: o.text(NUMBER_KEY).into(),
            description: o.text(DESCRIPTION_KEY).into(),
        }
    }

    /// Its properties, once it may stand in `variant`, as configuration `own` if it is there
    /// already.
    fn checked(
        &self,
        doc: &Document,
        variant: ObjectId,
        own: Option<ObjectId>,
    ) -> Result<[(&'static str, String); 4], String> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err("A configuration needs a name".into());
        }
        if configurations(doc, variant)
            .iter()
            .any(|o| Some(o.id) != own && o.text(NAME_KEY) == name)
        {
            return Err(format!(
                "The variant has a configuration named {name} already"
            ));
        }
        let known: Vec<&str> = options(doc).iter().map(|o| o.text(NAME_KEY)).collect();
        if let Some(x) = self.options.iter().find(|x| !known.contains(&x.as_str())) {
            return Err(format!("There is no electrical option {x}"));
        }
        Ok([
            (NAME_KEY, name.to_string()),
            (OPTIONS_KEY, self.options.join("\n")),
            (NUMBER_KEY, self.number.trim().to_string()),
            (DESCRIPTION_KEY, self.description.trim().to_string()),
        ])
    }
}

/// The documents of `o`'s variant that show or are derived for configuration `o`.
fn shown_in<'a>(doc: &'a Document, o: &'a Object) -> impl Iterator<Item = ObjectId> + 'a {
    o.parent
        .into_iter()
        .flat_map(|v| doc.children(v))
        .filter(|d| !o.text(NAME_KEY).is_empty() && d.text(SELECTED_KEY) == o.text(NAME_KEY))
        .map(|d| d.id)
}

/// The changes making configuration `id` what `c` says (HPRJ-022). The documents that show
/// it follow its name.
pub fn edit_configuration(
    doc: &Document,
    id: ObjectId,
    c: &Configuration,
) -> Result<Vec<Change>, String> {
    let o = doc.get(id).ok_or("No such configuration")?;
    let variant = o.parent.ok_or("No such variant")?;
    let props = c.checked(doc, variant, Some(id))?;
    let mut out = Vec::new();
    for (k, v) in props {
        if o.text(k) != v {
            if k == NAME_KEY {
                let v = || Value::Text(v.clone());
                out.extend(shown_in(doc, o).map(|d| Change::set(d, SELECTED_KEY, v())));
            }
            out.push(Change::set(id, k, Value::Text(v)));
        }
    }
    Ok(out)
}

/// The changes deleting configuration `id`: the documents that show it show everything.
pub fn delete_configuration(doc: &Document, id: ObjectId) -> Vec<Change> {
    let mut out: Vec<Change> = doc.get(id).map_or_else(Vec::new, |o| {
        shown_in(doc, o)
            .map(|d| Change::set(d, SELECTED_KEY, Value::Text(String::new())))
            .collect()
    });
    out.extend(crate::command::remove_subtree(doc, id));
    out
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
    let mut o = Object::new(CONFIGURATION_CLASS);
    o.parent = Some(variant);
    for (k, v) in c.checked(doc, variant, None)? {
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

    #[test]
    fn what_refers_to_an_option_or_configuration_follows_its_name() {
        let (mut s, v, d) = project();
        let cs = paste_options(&s.doc, "ABS\nAC\n").unwrap();
        s.commit("options", cs).unwrap();
        let cs = paste_configurations(&s.doc, v, "Basic;x;x\nFull;x;x\n").unwrap();
        s.commit("configurations", cs).unwrap();
        let mut o = Object::new(crate::harness_doc::PLACEMENT_CLASS);
        o.parent = Some(d);
        let part = o.id;
        s.commit("object", vec![Change::Insert(o)]).unwrap();
        let cs = set_object_options(&s.doc, part, &["AC".into()]).unwrap();
        s.commit("options", cs).unwrap();
        let c = select(&s.doc, d, "Basic").unwrap();
        s.commit("select", vec![c]).unwrap();

        let ac = options(&s.doc)[1].id;
        assert!(edit_option(&s.doc, ac, "ABS", "").is_err());
        let cs = edit_option(&s.doc, ac, "Climate", "Two zones").unwrap();
        s.commit("rename", cs).unwrap();
        let basic = configurations(&s.doc, v)[0];
        assert_eq!(configuration_options(basic), ["ABS", "Climate"]);
        assert_eq!(object_options(s.doc.get(part).unwrap()), ["Climate"]);

        let mut c = Configuration::of(basic);
        let id = basic.id;
        c.name = "Full".into();
        assert!(edit_configuration(&s.doc, id, &c).is_err());
        c.name = "Entry".into();
        let cs = edit_configuration(&s.doc, id, &c).unwrap();
        s.commit("rename", cs).unwrap();
        assert_eq!(selected(&s.doc, s.doc.get(d).unwrap()).unwrap().id, id);

        s.commit("delete", delete_option(&s.doc, ac)).unwrap();
        assert!(object_options(s.doc.get(part).unwrap()).is_empty());
        let left = configuration_options(s.doc.get(id).unwrap());
        assert_eq!(left, ["ABS"]);
        s.commit("delete", delete_configuration(&s.doc, id))
            .unwrap();
        assert_eq!(s.doc.get(d).unwrap().text(SELECTED_KEY), "");
        // HPRJ-022: a column not named yet is headed "Function [number]".
        assert_eq!(new_option_name(&s.doc), "Function 1");
        assert_eq!(new_configuration_name(&s.doc, v), "Configuration 1");
    }
}
