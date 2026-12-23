//! Project options (T6.11, ADR-0089; spec MAC-026…029): groups, options and sections stored
//! in the project, switching with exclusive groups, the members a section holds, deletion
//! with the members of switched-off options, and [`Hidden`], the filter the derived views
//! ask what a switched-off option takes out of the project.

use std::collections::HashSet;

use crate::command::Change;
use crate::format::Choice;
use crate::object::{Document, Object, ObjectId};
use crate::value::{MlText, Value};

pub const GROUP_CLASS: &str = "project_option_group";
pub const OPTION_CLASS: &str = "project_option";
pub const SECTION_CLASS: &str = "project_option_section";

/// The name of a group, option or section: one language, identifying.
pub const NAME_KEY: &str = "project_option.name";
/// Its description, multilingual.
pub const DESCRIPTION_KEY: &str = "project_option.description";
/// An option's group (its id; empty: none).
pub const GROUP_KEY: &str = "project_option.group";
/// Whether an option is on.
pub const ON_KEY: &str = "project_option.on";
/// A section's option (its id).
pub const OPTION_KEY: &str = "project_option.option";
/// A section's kind ([`SectionKind`] code).
pub const KIND_KEY: &str = "project_option.kind";
/// A section's members, one id per line.
pub const MEMBERS_KEY: &str = "project_option.members";
/// Project setting (MAC-029): switched-off page elements are drawn lighter instead of being
/// hidden.
pub const TRANSPARENT_SETTING: &str = "project.options.transparent";
/// User setting: the palette colour switched-off options are drawn in when transparent.
pub const FADED_COLOR_SETTING: &str = "user.display.project_option_color";

crate::format::choice_enum!(
    /// What a section holds (MAC-028): pages, or objects (page elements, unplaced functions
    /// and connections); never both.
    SectionKind {
        Pages = 0 => "Pages",
        Objects = 1 => "Objects",
    }
);

/// A project options group.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub id: ObjectId,
    pub name: String,
}

/// A project option.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectOption {
    pub id: ObjectId,
    pub name: String,
    pub group: Option<ObjectId>,
    pub on: bool,
}

/// A section of a project option.
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    pub id: ObjectId,
    pub name: String,
    pub option: Option<ObjectId>,
    pub kind: SectionKind,
    pub members: Vec<ObjectId>,
}

fn id_of(o: &Object, key: &str) -> Option<ObjectId> {
    ObjectId::parse(o.text(key))
}

fn ids_text(ids: &[ObjectId]) -> String {
    ids.iter()
        .map(ObjectId::to_string)
        .collect::<Vec<_>>()
        .join("\n")
}

impl ProjectOption {
    fn of(o: &Object) -> ProjectOption {
        ProjectOption {
            id: o.id,
            name: o.text(NAME_KEY).to_string(),
            group: id_of(o, GROUP_KEY),
            on: matches!(o.get(ON_KEY), Some(Value::Bool(true))),
        }
    }
}

impl Section {
    fn of(o: &Object) -> Section {
        Section {
            id: o.id,
            name: o.text(NAME_KEY).to_string(),
            option: id_of(o, OPTION_KEY),
            kind: match o.get(KIND_KEY) {
                Some(Value::Int(1)) => SectionKind::Objects,
                _ => SectionKind::Pages,
            },
            members: o
                .text(MEMBERS_KEY)
                .lines()
                .filter_map(ObjectId::parse)
                .collect(),
        }
    }
}

/// The project's groups, by name.
pub fn groups(doc: &Document) -> Vec<Group> {
    let mut v: Vec<Group> = doc
        .of_class(GROUP_CLASS)
        .map(|o| Group {
            id: o.id,
            name: o.text(NAME_KEY).to_string(),
        })
        .collect();
    v.sort_by(|a, b| {
        crate::page::NaturalKey::new(&a.name).cmp(&crate::page::NaturalKey::new(&b.name))
    });
    v
}

/// The project's options, by name.
pub fn options(doc: &Document) -> Vec<ProjectOption> {
    let mut v: Vec<ProjectOption> = doc.of_class(OPTION_CLASS).map(ProjectOption::of).collect();
    v.sort_by(|a, b| {
        crate::page::NaturalKey::new(&a.name).cmp(&crate::page::NaturalKey::new(&b.name))
    });
    v
}

/// The project's sections, by name.
pub fn sections(doc: &Document) -> Vec<Section> {
    let mut v: Vec<Section> = doc.of_class(SECTION_CLASS).map(Section::of).collect();
    v.sort_by(|a, b| {
        crate::page::NaturalKey::new(&a.name).cmp(&crate::page::NaturalKey::new(&b.name))
    });
    v
}

fn named(class: &str, root: ObjectId, name: &str, description: &MlText) -> Object {
    let mut o = Object::new(class);
    o.parent = Some(root);
    o.props
        .insert_raw(NAME_KEY, 0, Value::Text(name.trim().to_string()));
    if !description.is_empty() {
        o.props
            .insert_raw(DESCRIPTION_KEY, 0, Value::MlText(description.clone()));
    }
    o
}

/// A new group (MAC-027); refused when one of that name exists or the name is empty.
pub fn new_group(
    doc: &Document,
    root: ObjectId,
    name: &str,
    description: &MlText,
) -> Result<(ObjectId, Change), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Enter a name".into());
    }
    if groups(doc).iter().any(|g| g.name == name) {
        return Err(format!("A project options group '{name}' exists"));
    }
    let o = named(GROUP_CLASS, root, name, description);
    Ok((o.id, Change::Insert(o)))
}

/// A new option in `group` (MAC-027), switched on, the others of its group off. Names are
/// unique within a group.
pub fn new_option(
    doc: &Document,
    root: ObjectId,
    name: &str,
    description: &MlText,
    group: Option<ObjectId>,
) -> Result<(ObjectId, Vec<Change>), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Enter a name".into());
    }
    if options(doc)
        .iter()
        .any(|o| o.name == name && o.group == group)
    {
        return Err(format!("A project option '{name}' exists"));
    }
    let mut o = named(OPTION_CLASS, root, name, description);
    if let Some(g) = group {
        o.props.insert_raw(GROUP_KEY, 0, Value::Text(g.to_string()));
    }
    o.props.insert_raw(ON_KEY, 0, Value::Bool(true));
    let id = o.id;
    let mut changes = vec![Change::Insert(o)];
    changes.extend(others_off(doc, id, group));
    Ok((id, changes))
}

/// The changes switching the options of `group` other than `except` off.
fn others_off(doc: &Document, except: ObjectId, group: Option<ObjectId>) -> Vec<Change> {
    let Some(g) = group else {
        return Vec::new();
    };
    options(doc)
        .into_iter()
        .filter(|o| o.id != except && o.group == Some(g) && o.on)
        .map(|o| Change::set(o.id, ON_KEY, Value::Bool(false)))
        .collect()
}

/// Switching option `id` (MAC-026, MAC-029): on turns the other options of its group off.
/// Switching on is refused while a page a section of it holds is missing, or lies in a
/// section of another option that is off, naming that option.
pub fn switch(doc: &Document, id: ObjectId, on: bool) -> Result<Vec<Change>, String> {
    let o = doc
        .get(id)
        .filter(|o| o.class == OPTION_CLASS)
        .map(ProjectOption::of)
        .ok_or("Not a project option")?;
    let mut changes = vec![Change::set(id, ON_KEY, Value::Bool(on))];
    if !on {
        return Ok(changes);
    }
    changes.extend(others_off(doc, id, o.group));
    // The state after switching: the other options of the group off.
    let switched_off: Vec<ObjectId> = changes
        .iter()
        .filter_map(|c| match c {
            Change::SetProp {
                id: x,
                value: Some(Value::Bool(false)),
                ..
            } => Some(*x),
            _ => None,
        })
        .collect();
    let off = |opt: &ProjectOption| (!opt.on || switched_off.contains(&opt.id)) && opt.id != id;
    let all = options(doc);
    let secs = sections(doc);
    for s in secs.iter().filter(|s| s.option == Some(id)) {
        for m in &s.members {
            let Some(member) = doc.get(*m) else {
                if s.kind == SectionKind::Pages {
                    return Err(format!(
                        "A page of section '{}' is missing: the option cannot be switched on",
                        s.name
                    ));
                }
                continue;
            };
            // A page hidden by another, switched-off option.
            let page = match s.kind {
                SectionKind::Pages => Some(member.id),
                SectionKind::Objects => member.parent,
            };
            for other in secs.iter().filter(|x| x.option != Some(id)) {
                if other.kind == SectionKind::Pages
                    && page.is_some_and(|p| other.members.contains(&p))
                    && let Some(opt) = all.iter().find(|o| Some(o.id) == other.option)
                    && off(opt)
                {
                    return Err(format!(
                        "The page lies in project option '{}', which is off: switch it on first",
                        opt.name
                    ));
                }
            }
        }
    }
    Ok(changes)
}

/// What objects `ids` are as section members (MAC-028): all pages, all objects, or a mix
/// (refused).
pub fn kind_of(doc: &Document, ids: &[ObjectId]) -> Result<SectionKind, String> {
    let mut kind = None;
    for id in ids {
        let o = doc.get(*id).ok_or("An object is gone")?;
        let k = if o.class == crate::props::class::PAGE {
            SectionKind::Pages
        } else if o
            .parent
            .and_then(|p| doc.get(p))
            .is_some_and(|p| p.class == crate::props::class::PAGE)
            || o.class == crate::function::CLASS
            || o.class == crate::connection::CLASS
        {
            SectionKind::Objects
        } else {
            return Err("This object cannot belong to a section".into());
        };
        match kind {
            None => kind = Some(k),
            Some(x) if x != k => {
                return Err("A section holds either pages or objects, not both".into());
            }
            _ => {}
        }
    }
    kind.ok_or_else(|| "Select the pages or objects of the section".to_string())
}

/// A new section of `option` holding `members` (MAC-028); refused for a mix of pages and
/// objects. The option is switched on, the others of its group off.
pub fn new_section(
    doc: &Document,
    root: ObjectId,
    option: ObjectId,
    name: &str,
    description: &MlText,
    members: &[ObjectId],
) -> Result<(ObjectId, Vec<Change>), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Enter a name".into());
    }
    let kind = kind_of(doc, members)?;
    let mut o = named(SECTION_CLASS, root, name, description);
    o.props
        .insert_raw(OPTION_KEY, 0, Value::Text(option.to_string()));
    o.props.insert_raw(KIND_KEY, 0, Value::Int(kind.code()));
    o.props
        .insert_raw(MEMBERS_KEY, 0, Value::Text(ids_text(members)));
    let id = o.id;
    let mut changes = vec![Change::Insert(o)];
    changes.extend(switch_on_unchecked(doc, option));
    Ok((id, changes))
}

fn switch_on_unchecked(doc: &Document, option: ObjectId) -> Vec<Change> {
    let group = doc.get(option).and_then(|o| id_of(o, GROUP_KEY));
    let mut c = vec![Change::set(option, ON_KEY, Value::Bool(true))];
    c.extend(others_off(doc, option, group));
    c
}

/// Assign objects to the section (MAC-028): `ids` must be of the section's kind; with
/// `replace` they become its members, else they are added.
pub fn assign(
    doc: &Document,
    section: ObjectId,
    ids: &[ObjectId],
    replace: bool,
) -> Result<Vec<Change>, String> {
    let s = doc
        .get(section)
        .filter(|o| o.class == SECTION_CLASS)
        .map(Section::of)
        .ok_or("Not a section")?;
    let kind = kind_of(doc, ids)?;
    if kind != s.kind {
        return Err(match s.kind {
            SectionKind::Pages => "A section of pages takes only pages".into(),
            SectionKind::Objects => "A section of objects takes no pages".into(),
        });
    }
    let mut members = if replace { Vec::new() } else { s.members };
    for id in ids {
        if !members.contains(id) {
            members.push(*id);
        }
    }
    Ok(vec![Change::set(
        section,
        MEMBERS_KEY,
        Value::Text(ids_text(&members)),
    )])
}

/// Moves section `section` to option `option` (MAC-028: editing its properties); the option
/// is switched on, the others of its group off.
pub fn move_section(doc: &Document, section: ObjectId, option: ObjectId) -> Vec<Change> {
    let mut c = vec![Change::set(
        section,
        OPTION_KEY,
        Value::Text(option.to_string()),
    )];
    c.extend(switch_on_unchecked(doc, option));
    c
}

/// The placeholder objects option `option` holds (MAC-026, MAC-031): those that are members
/// of its sections and those on the pages its sections hold, each once, in section order.
pub fn placeholders_of(doc: &Document, option: ObjectId) -> Vec<ObjectId> {
    let mut out = Vec::new();
    for s in sections(doc).iter().filter(|s| s.option == Some(option)) {
        for m in s.members.iter().filter_map(|m| doc.get(*m)) {
            let found: Vec<ObjectId> = if crate::placeholder::is(m) {
                vec![m.id]
            } else if m.class == crate::props::class::PAGE {
                doc.children(m.id)
                    .filter(|c| crate::placeholder::is(c))
                    .map(|c| c.id)
                    .collect()
            } else {
                Vec::new()
            };
            for p in found {
                if !out.contains(&p) {
                    out.push(p);
                }
            }
        }
    }
    out
}

/// The objects group, option or section `id` holds (MAC-030: Select associated objects):
/// the members of its sections, each once.
pub fn members_of(doc: &Document, id: ObjectId) -> Vec<ObjectId> {
    let Some(o) = doc.get(id) else {
        return Vec::new();
    };
    let opts: Vec<ObjectId> = match o.class.as_str() {
        GROUP_CLASS => options(doc)
            .into_iter()
            .filter(|x| x.group == Some(id))
            .map(|x| x.id)
            .collect(),
        OPTION_CLASS => vec![id],
        SECTION_CLASS => {
            return Section::of(o).members;
        }
        _ => return Vec::new(),
    };
    let mut out = Vec::new();
    for s in sections(doc)
        .into_iter()
        .filter(|s| s.option.is_some_and(|x| opts.contains(&x)))
    {
        for m in s.members {
            if !out.contains(&m) {
                out.push(m);
            }
        }
    }
    out
}

/// Editing group, option or section `id`'s properties (MAC-027, MAC-028): its name, unique
/// among its kind (options within their group), and its description.
pub fn edit(
    doc: &Document,
    id: ObjectId,
    name: &str,
    description: &MlText,
) -> Result<Vec<Change>, String> {
    let o = doc.get(id).ok_or("The object is gone")?;
    let name = name.trim();
    if name.is_empty() {
        return Err("Enter a name".into());
    }
    let taken = match o.class.as_str() {
        GROUP_CLASS => groups(doc).iter().any(|g| g.id != id && g.name == name),
        OPTION_CLASS => {
            let group = id_of(o, GROUP_KEY);
            options(doc)
                .iter()
                .any(|x| x.id != id && x.name == name && x.group == group)
        }
        SECTION_CLASS => false,
        _ => return Err("Not a project options group, option or section".into()),
    };
    if taken {
        return Err(format!("'{name}' exists"));
    }
    Ok(vec![
        Change::set(id, NAME_KEY, Value::Text(name.to_string())),
        Change::SetProp {
            id,
            key: DESCRIPTION_KEY.into(),
            slot: 0,
            value: (!description.is_empty()).then(|| Value::MlText(description.clone())),
        },
    ])
}

/// Deleting group, option or section `id` (MAC-026, MAC-027): a group with its options,
/// an option with its sections; the members of a deleted section of an option that is off
/// are deleted with it, those of one that is on stay. Pages go as pages do.
pub fn delete(doc: &Document, id: ObjectId) -> Result<Vec<Change>, String> {
    let o = doc.get(id).ok_or("The object is gone")?;
    let mut opts: Vec<ProjectOption> = Vec::new();
    let mut gone: Vec<ObjectId> = vec![id];
    match o.class.as_str() {
        GROUP_CLASS => {
            opts = options(doc)
                .into_iter()
                .filter(|x| x.group == Some(id))
                .collect();
        }
        OPTION_CLASS => opts.push(ProjectOption::of(o)),
        SECTION_CLASS => {}
        _ => return Err("Not a project options group, option or section".into()),
    }
    gone.extend(opts.iter().map(|x| x.id));
    let secs: Vec<Section> = sections(doc)
        .into_iter()
        .filter(|s| s.id == id || s.option.is_some_and(|x| opts.iter().any(|o| o.id == x)))
        .collect();
    let all = options(doc);
    let mut pages = Vec::new();
    let mut objects = Vec::new();
    for s in &secs {
        gone.push(s.id);
        let on = all
            .iter()
            .find(|o| Some(o.id) == s.option)
            .is_some_and(|o| o.on);
        if on {
            continue;
        }
        for m in &s.members {
            if doc.get(*m).is_none() {
                continue;
            }
            match s.kind {
                SectionKind::Pages => pages.push(*m),
                SectionKind::Objects => objects.push(*m),
            }
        }
    }
    let mut changes = Vec::new();
    for m in objects {
        changes.extend(crate::command::remove_subtree(doc, m));
    }
    if !pages.is_empty() {
        changes.extend(crate::page::delete_pages(doc, &pages).map_err(|e| e.to_string())?);
    }
    gone.sort();
    gone.dedup();
    changes.extend(gone.into_iter().map(Change::Remove));
    Ok(changes)
}

/// What the switched-off options take out of the project (ADR-0089): the members of their
/// sections and everything below a hidden page or object. Empty in a project without
/// sections.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Hidden {
    ids: HashSet<ObjectId>,
}

thread_local! {
    /// The last [`Hidden`] worked out, by the document revision it was worked out for:
    /// checks and connection derivation ask once per object or page.
    static CACHE: std::cell::RefCell<Option<(u64, std::rc::Rc<Hidden>)>> =
        const { std::cell::RefCell::new(None) };
}

impl Hidden {
    /// What `doc`'s switched-off options hide; cached per document revision (revisions are
    /// unique across documents, ADR-0001).
    pub fn of(doc: &Document) -> std::rc::Rc<Hidden> {
        let rev = doc.revision();
        if let Some(h) = CACHE.with(|c| {
            c.borrow()
                .as_ref()
                .filter(|(r, _)| *r == rev && rev != 0)
                .map(|(_, h)| h.clone())
        }) {
            return h;
        }
        let h = std::rc::Rc::new(Hidden::compute(doc));
        CACHE.with(|c| *c.borrow_mut() = Some((rev, h.clone())));
        h
    }

    fn compute(doc: &Document) -> Hidden {
        let mut ids = HashSet::new();
        let mut sections = doc.of_class(SECTION_CLASS).peekable();
        if sections.peek().is_none() {
            return Hidden { ids };
        }
        let off: HashSet<ObjectId> = doc
            .of_class(OPTION_CLASS)
            .filter(|o| !matches!(o.get(ON_KEY), Some(Value::Bool(true))))
            .map(|o| o.id)
            .collect();
        for s in sections.map(Section::of) {
            if s.option.is_some_and(|o| off.contains(&o)) {
                ids.extend(s.members);
            }
        }
        Hidden { ids }
    }

    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    /// Whether `o` is hidden: a member of a switched-off section, or below one (its page,
    /// its function).
    pub fn hides(&self, doc: &Document, o: &Object) -> bool {
        if self.ids.is_empty() {
            return false;
        }
        let mut cur = Some(o);
        for _ in 0..8 {
            let Some(x) = cur else { return false };
            if self.ids.contains(&x.id) {
                return true;
            }
            cur = x.parent.and_then(|p| doc.get(p));
        }
        false
    }

    /// [`Self::hides`] by id.
    pub fn hides_id(&self, doc: &Document, id: ObjectId) -> bool {
        doc.get(id).is_some_and(|o| self.hides(doc, o))
    }
}

/// Whether `o` is hidden by a switched-off project option (ADR-0089); for single checks, as
/// it works out [`Hidden`] each time.
pub fn is_hidden(doc: &Document, o: &Object) -> bool {
    Hidden::of(doc).hides(doc, o)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::PropertyRegistry;

    fn project() -> (Session, ObjectId, ObjectId) {
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let root = Object::new(crate::props::class::PROJECT);
        let r = root.id;
        let mut page = Object::new(crate::props::class::PAGE);
        page.parent = Some(r);
        let p = page.id;
        s.commit_system("root", vec![Change::Insert(root), Change::Insert(page)])
            .unwrap();
        (s, r, p)
    }

    fn on(s: &Session, id: ObjectId) -> bool {
        options(&s.doc).iter().find(|o| o.id == id).unwrap().on
    }

    #[test]
    fn an_option_switched_on_turns_the_others_of_its_group_off() {
        // MAC-026 AC: O1 on, O2 of the same group switched on: O1 off, O2 on, O1's objects
        // hidden. MAC-027: typing a new group creates it.
        let (mut s, root, page) = project();
        let mut f = Object::new(crate::function::CLASS);
        f.parent = Some(page);
        let fid = f.id;
        s.commit("f", vec![Change::Insert(f)]).unwrap();
        let (g, c) = new_group(&s.doc, root, "Voltage", &MlText::default()).unwrap();
        s.commit("g", vec![c]).unwrap();
        let (o1, c) = new_option(&s.doc, root, "O1", &MlText::default(), Some(g)).unwrap();
        s.commit("o1", c).unwrap();
        let (_, c) = new_section(&s.doc, root, o1, "S1", &MlText::default(), &[fid]).unwrap();
        s.commit("s1", c).unwrap();
        let (o2, c) = new_option(&s.doc, root, "O2", &MlText::default(), Some(g)).unwrap();
        s.commit("o2", c).unwrap();
        assert!(
            on(&s, o2) && !on(&s, o1),
            "a new option is on, its peers off"
        );
        assert!(is_hidden(&s.doc, s.doc.get(fid).unwrap()));
        let c = switch(&s.doc, o1, true).unwrap();
        s.commit("switch", c).unwrap();
        assert!(on(&s, o1) && !on(&s, o2));
        assert!(!is_hidden(&s.doc, s.doc.get(fid).unwrap()));
        // Options without a group switch alone.
        let (o3, c) = new_option(&s.doc, root, "O3", &MlText::default(), None).unwrap();
        s.commit("o3", c).unwrap();
        assert!(on(&s, o1) && on(&s, o3));
        assert!(new_group(&s.doc, root, "Voltage", &MlText::default()).is_err());
    }

    #[test]
    fn sections_hold_one_kind_and_hide_a_page_with_its_content() {
        // MAC-028 AC: assigning functions to a page section is refused; a hidden page hides
        // what lies on it.
        let (mut s, root, page) = project();
        let mut f = Object::new(crate::function::CLASS);
        f.parent = Some(page);
        let fid = f.id;
        s.commit("f", vec![Change::Insert(f)]).unwrap();
        let (o, c) = new_option(&s.doc, root, "O", &MlText::default(), None).unwrap();
        s.commit("o", c).unwrap();
        assert!(new_section(&s.doc, root, o, "Mix", &MlText::default(), &[page, fid]).is_err());
        let (sec, c) = new_section(&s.doc, root, o, "P", &MlText::default(), &[page]).unwrap();
        s.commit("s", c).unwrap();
        let err = assign(&s.doc, sec, &[fid], false).unwrap_err();
        assert!(err.contains("only pages"), "{err}");
        let c = switch(&s.doc, o, false).unwrap();
        s.commit("off", c).unwrap();
        let h = Hidden::of(&s.doc);
        assert!(h.hides_id(&s.doc, page) && h.hides_id(&s.doc, fid));
        assert!(!h.hides_id(&s.doc, root));
    }

    #[test]
    fn deleting_an_option_deletes_the_members_only_when_it_is_off() {
        // MAC-026: objects of on options remain, those of off options are deleted.
        let (mut s, root, page) = project();
        let make = |s: &mut Session| {
            let mut f = Object::new(crate::function::CLASS);
            f.parent = Some(page);
            let id = f.id;
            s.commit("f", vec![Change::Insert(f)]).unwrap();
            id
        };
        let (a, b) = (make(&mut s), make(&mut s));
        let (on_opt, c) = new_option(&s.doc, root, "On", &MlText::default(), None).unwrap();
        s.commit("o", c).unwrap();
        let (_, c) = new_section(&s.doc, root, on_opt, "A", &MlText::default(), &[a]).unwrap();
        s.commit("s", c).unwrap();
        let (off_opt, c) = new_option(&s.doc, root, "Off", &MlText::default(), None).unwrap();
        s.commit("o", c).unwrap();
        let (_, c) = new_section(&s.doc, root, off_opt, "B", &MlText::default(), &[b]).unwrap();
        s.commit("s", c).unwrap();
        let c = switch(&s.doc, off_opt, false).unwrap();
        s.commit("off", c).unwrap();
        for o in [on_opt, off_opt] {
            let c = delete(&s.doc, o).unwrap();
            s.commit("del", c).unwrap();
        }
        assert!(s.doc.get(a).is_some(), "the on option's object stays");
        assert!(s.doc.get(b).is_none(), "the off option's object goes");
        assert!(sections(&s.doc).is_empty() && options(&s.doc).is_empty());
    }

    #[test]
    fn a_section_moves_to_another_option_which_is_switched_on() {
        // MAC-028: moving a section by its properties switches its new option on and that
        // option's group peers off; names stay unique among options of a group.
        let (mut s, root, page) = project();
        let (g, c) = new_group(&s.doc, root, "G", &MlText::default()).unwrap();
        s.commit("g", vec![c]).unwrap();
        let (a, c) = new_option(&s.doc, root, "A", &MlText::default(), Some(g)).unwrap();
        s.commit("a", c).unwrap();
        let (sec, c) = new_section(&s.doc, root, a, "S", &MlText::default(), &[page]).unwrap();
        s.commit("s", c).unwrap();
        let (b, c) = new_option(&s.doc, root, "B", &MlText::default(), Some(g)).unwrap();
        s.commit("b", c).unwrap();
        let c = switch(&s.doc, a, true).unwrap();
        s.commit("a on", c).unwrap();
        let c = move_section(&s.doc, sec, b);
        s.commit("move", c).unwrap();
        assert_eq!(sections(&s.doc)[0].option, Some(b));
        assert!(on(&s, b) && !on(&s, a));
        assert!(edit(&s.doc, b, "A", &MlText::default()).is_err());
        let c = edit(&s.doc, b, "B2", &MlText::default()).unwrap();
        s.commit("edit", c).unwrap();
        assert!(options(&s.doc).iter().any(|o| o.name == "B2"));
    }
}
