//! Part variants, additional info, attached documents and accessories (T10.17; spec
//! HPRT-003, HPRT-006, HPRT-007, HPRT-010, HLIB-035, HLIB-075): New variant, identifiers of
//! at most 3 characters unique within the part number; typed free properties kept apart from
//! user-defined ones; the preview image; attached documents (linked, embedded, web link);
//! accessories with the mandatory flag, a count or a length and the place graphically
//! column; alternative parts of the same type only; accessory lists.

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::harness_library::{self as hl};
use crate::object::{Document, Object, ObjectId};
use crate::parts;
use crate::value::Value;

/// The free properties of a part, as JSON (HPRT-006; HLIB-075: apart from the user-defined
/// properties of the property registry).
pub const FREE_KEY: &str = "part.harness_free_properties";
/// The preview image chosen with Load (HPRT-006); empty: the automatic preview.
pub const PREVIEW_KEY: &str = "part.harness_preview";
/// An attached document (HPRT-007), under its part.
pub const DOCUMENT_CLASS: &str = "harness_attached_document";
pub const DOC_KIND_KEY: &str = "harness_attached_document.kind";
pub const DOC_NAME_KEY: &str = "harness_attached_document.name";
pub const DOC_PATH_KEY: &str = "harness_attached_document.path";
pub const DOC_DATA_KEY: &str = "harness_attached_document.data";
pub const DOC_DESCRIPTION_KEY: &str = "harness_attached_document.description";
/// An accessory or alternative of a part (HPRT-010), under its part.
pub const LINK_CLASS: &str = "harness_part_link";
pub const LINK_KIND_KEY: &str = "harness_part_link.kind";
pub const LINK_NUMBER_KEY: &str = "harness_part_link.number";
pub const LINK_VARIANT_KEY: &str = "harness_part_link.variant";
pub const LINK_MANDATORY_KEY: &str = "harness_part_link.mandatory";
/// A count ("2") or a length ("150 mm").
pub const LINK_AMOUNT_KEY: &str = "harness_part_link.amount";
/// The place graphically column (HLIB-075).
pub const LINK_GRAPHICAL_KEY: &str = "harness_part_link.graphical";
/// An accessory list of the library (HLIB-035), under the library root; its members are
/// links under it.
pub const LIST_CLASS: &str = "harness_accessory_list";
pub const LIST_NAME_KEY: &str = "harness_accessory_list.name";
/// The longest accessory list name (HLIB-035).
pub const LIST_NAME_MAX: usize = 40;
/// The longest variant identifier (HPRT-003).
pub const VARIANT_MAX: usize = 3;

/// A free property's type (HPRT-006).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FreeType {
    YesNo,
    Color,
    Date,
    Text,
    WithUnit,
}

impl FreeType {
    pub const ALL: [FreeType; 5] = [
        FreeType::Text,
        FreeType::YesNo,
        FreeType::Color,
        FreeType::Date,
        FreeType::WithUnit,
    ];

    pub fn label(self) -> &'static str {
        match self {
            FreeType::YesNo => "Yes/no",
            FreeType::Color => "Color",
            FreeType::Date => "Date",
            FreeType::Text => "Text",
            FreeType::WithUnit => "With unit",
        }
    }
}

/// A free property: name, type, value as text (dates `YYYY-MM-DD`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Free {
    pub name: String,
    pub kind: FreeType,
    pub value: String,
    /// The unit a number without one gets, of the quantity chosen for a property with unit
    /// (HPRT-006).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub unit: String,
    /// The user changed it after it came into existence, so an import keeps it (HLIB-016).
    /// Lists stored before this flag existed count as edited: nothing of them may get lost.
    #[serde(default = "edited")]
    pub edited: bool,
}

/// The user setting that lets free properties be edited (HPRT-006).
pub const EDIT_FREE_SETTING: &str = "user.harness.edit_free_properties";

fn edited() -> bool {
    true
}

/// `after` with the properties the user changed against `before` marked as edited
/// (HLIB-016); a new one is not, and one marked before stays so.
pub fn mark_edited(before: &[Free], after: &[Free]) -> Vec<Free> {
    after
        .iter()
        .map(|f| {
            let old = before.iter().find(|b| b.name == f.name);
            Free {
                edited: old.is_some_and(|b| {
                    b.edited || b.kind != f.kind || !b.value.is_empty() && b.value != f.value
                }),
                ..f.clone()
            }
        })
        .collect()
}

/// A part's free properties once an import with `new` ones replaces the part (HLIB-016):
/// those the user edited are kept, the untouched ones make way for the new part's.
pub fn replaced(old: &[Free], new: &[Free]) -> Vec<Free> {
    let mut out: Vec<Free> = old.iter().filter(|f| f.edited).cloned().collect();
    for f in new {
        if !out.iter().any(|x| x.name == f.name) {
            out.push(f.clone());
        }
    }
    out
}

pub fn free_properties(o: &Object) -> Vec<Free> {
    free_list(o.text(FREE_KEY))
}

/// Free properties stored as JSON text: a part's, or an imported 3D window object's
/// custom properties (ADR-0161).
pub fn free_list(text: &str) -> Vec<Free> {
    if text.is_empty() {
        Vec::new()
    } else {
        serde_json::from_str(text).unwrap_or_default()
    }
}

fn valid_date(v: &str) -> bool {
    let p: Vec<&str> = v.trim().split('-').collect();
    matches!(p.as_slice(), [y, m, d]
        if y.len() == 4
            && y.parse::<u32>().is_ok()
            && m.parse::<u32>().is_ok_and(|m| (1..=12).contains(&m))
            && d.parse::<u32>().is_ok_and(|d| (1..=31).contains(&d)))
}

/// The change setting part `o`'s free properties (HPRT-006): names unique, values of their
/// type.
pub fn set_free_properties(o: &Object, all: &[Free]) -> Result<Change, String> {
    set_free(o.id, FREE_KEY, all)
}

/// The change setting object `id`'s free properties stored under `key` (a part's, HPRT-006;
/// a harness project's, variant's or document's, HPRJ-017): names unique, values of their
/// type.
pub fn set_free(id: ObjectId, key: &str, all: &[Free]) -> Result<Change, String> {
    let mut names: Vec<&str> = Vec::new();
    for f in all {
        let n = f.name.trim();
        if n.is_empty() {
            return Err("A free property needs a name".into());
        }
        if names.contains(&n) {
            return Err(format!("There are two free properties named {n}"));
        }
        names.push(n);
        let v = f.value.trim();
        let ok = match f.kind {
            FreeType::YesNo => matches!(v, "" | "yes" | "no"),
            FreeType::Date => v.is_empty() || valid_date(v),
            FreeType::WithUnit => {
                let number = |n: &str| n.replace(',', ".").parse::<f64>().is_ok();
                let first = v.split_whitespace().next().unwrap_or("");
                v.is_empty()
                    || number(first)
                    || first
                        .split_once("..")
                        .is_some_and(|(a, b)| number(a) && number(b))
            }
            FreeType::Color | FreeType::Text => true,
        };
        if !ok {
            return Err(format!("{n}: {v} is no {}", f.kind.label().to_lowercase()));
        }
    }
    let all: Vec<Free> = all.iter().map(with_unit).collect();
    Ok(Change::set(
        id,
        key,
        Value::Text(serde_json::to_string(&all).expect("free properties serialize")),
    ))
}

/// `f` with its number, or both ends of its range, completed with its unit (HPRT-006).
fn with_unit(f: &Free) -> Free {
    let number = |t: &str| t.trim().replace(',', ".").parse::<f64>().is_ok();
    let v = f.value.trim();
    let bare = number(v)
        || v.split_once("..")
            .is_some_and(|(a, b)| number(a) && number(b));
    let mut out = f.clone();
    if f.kind == FreeType::WithUnit && !f.unit.is_empty() && bare {
        out.value = format!("{v} {}", f.unit);
    }
    out
}

/// The names of the free properties under `key` of `objects`, sorted and once each
/// (HPRJ-017: names can be chosen from those used before).
pub fn used_names<'a>(objects: impl Iterator<Item = &'a Object>, key: &str) -> Vec<String> {
    let mut out: Vec<String> = objects
        .flat_map(|o| free_list(o.text(key)))
        .map(|f| f.name)
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The texts of part `o`'s free properties for searching: names and values.
pub fn free_texts(o: &Object) -> Vec<String> {
    free_properties(o)
        .into_iter()
        .flat_map(|f| [f.name, f.value])
        .collect()
}

/// The variants of part `o`'s number.
pub fn variants<'a>(doc: &'a Document, o: &Object) -> Vec<&'a Object> {
    let n = parts::Part(o).number();
    doc.of_class(parts::CLASS)
        .filter(|p| parts::Part(p).number() == n)
        .collect()
}

/// The first free variant identifier of part `o`'s number: "1", "2" … (HPRT-003).
pub fn next_variant(doc: &Document, o: &Object) -> String {
    let taken: Vec<String> = variants(doc, o)
        .iter()
        .map(|p| parts::Part(p).variant().to_string())
        .collect();
    (1..)
        .map(|k| k.to_string())
        .find(|v| !taken.contains(v))
        .expect("a free identifier")
}

/// What is wrong with variant identifier `v` for part `o`, if anything (HPRT-003).
pub fn variant_problem(doc: &Document, o: &Object, v: &str) -> Option<String> {
    let v = v.trim();
    if v.chars().count() > VARIANT_MAX {
        return Some(format!(
            "A variant identifier has at most {VARIANT_MAX} characters"
        ));
    }
    variants(doc, o)
        .iter()
        .any(|p| p.id != o.id && parts::Part(p).variant() == v)
        .then(|| format!("{} already has a variant {v}", parts::Part(o).number()))
}

/// New variant (HPRT-003): a copy of part `id` with everything under it (its 2D and 3D
/// windows too), same number and version, the next free identifier.
pub fn new_variant(doc: &Document, id: ObjectId) -> Result<(ObjectId, Vec<Change>), String> {
    let o = doc.get(id).ok_or("No such part")?;
    let v = next_variant(doc, o);
    let (copy, mut out) = crate::harness_library_ops::copy_part(doc, id)?;
    if let Some(Change::Insert(top)) = out.first_mut() {
        top.props.insert_raw(
            parts::NUMBER_KEY,
            0,
            Value::Text(parts::Part(o).number().into()),
        );
        top.props.insert_raw(parts::VARIANT_KEY, 0, Value::Text(v));
    }
    Ok((copy, out))
}

/// The change setting part `id`'s variant identifier (HPRT-003).
pub fn set_variant(doc: &Document, id: ObjectId, v: &str) -> Result<Change, String> {
    let o = doc.get(id).ok_or("No such part")?;
    if let Some(p) = variant_problem(doc, o, v) {
        return Err(p);
    }
    Ok(Change::set(
        id,
        parts::VARIANT_KEY,
        Value::Text(v.trim().into()),
    ))
}

/// The kinds of attached document (HPRT-007).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocKind {
    /// A link to a file that stays where it is.
    Linked,
    /// A copy kept in the library.
    Embedded,
    /// A web link.
    Web,
}

impl DocKind {
    pub const ALL: [DocKind; 3] = [DocKind::Linked, DocKind::Embedded, DocKind::Web];

    pub fn key(self) -> &'static str {
        match self {
            DocKind::Linked => "linked",
            DocKind::Embedded => "embedded",
            DocKind::Web => "web",
        }
    }

    pub fn of(k: &str) -> Option<DocKind> {
        Self::ALL.into_iter().find(|d| d.key() == k)
    }
}

/// The attached documents of part `id`.
pub fn documents(doc: &Document, id: ObjectId) -> Vec<&Object> {
    doc.children(id)
        .filter(|o| o.class == DOCUMENT_CLASS)
        .collect()
}

/// Add (HPRT-007): a document of `kind` on part `part`: `path` a file or a web address;
/// embedded documents carry `data`, hex-encoded.
pub fn add_document(
    part: ObjectId,
    kind: DocKind,
    path: &str,
    data: Option<&[u8]>,
    description: &str,
) -> Result<(ObjectId, Change), String> {
    let p = path.trim();
    if p.is_empty() {
        return Err("Choose a file or enter a web address".into());
    }
    if kind == DocKind::Web && !(p.starts_with("http://") || p.starts_with("https://")) {
        return Err(format!("{p} is no web address"));
    }
    let name = std::path::Path::new(p)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.to_string());
    let mut o = Object::new(DOCUMENT_CLASS);
    o.parent = Some(part);
    for (k, v) in [
        (DOC_KIND_KEY, kind.key().to_string()),
        (DOC_NAME_KEY, name),
        (DOC_PATH_KEY, p.to_string()),
        (DOC_DESCRIPTION_KEY, description.to_string()),
    ] {
        o.props.insert_raw(k, 0, Value::Text(v));
    }
    if kind == DocKind::Embedded {
        let d = data.ok_or("An embedded document needs its file")?;
        let hex: String = d.iter().map(|b| format!("{b:02x}")).collect();
        o.props.insert_raw(DOC_DATA_KEY, 0, Value::Text(hex));
    }
    Ok((o.id, Change::Insert(o)))
}

/// An embedded document's bytes.
pub fn embedded_bytes(o: &Object) -> Option<Vec<u8>> {
    let t = o.text(DOC_DATA_KEY);
    (t.len().is_multiple_of(2) && !t.is_empty()).then(|| {
        (0..t.len())
            .step_by(2)
            .filter_map(|k| u8::from_str_radix(&t[k..k + 2], 16).ok())
            .collect()
    })
}

/// Writes embedded document `o` into its own new folder under `dir` and gives its path, to
/// be opened (HPRT-007). A program is refused: a library may come from someone else, and
/// opening a document must not run one.
pub fn unpack_document(o: &Object, dir: &std::path::Path) -> Result<std::path::PathBuf, String> {
    const PROGRAMS: &[&str] = &[
        "app", "bat", "cmd", "com", "command", "cpl", "desktop", "exe", "hta", "jar", "js", "jse",
        "lnk", "msc", "msi", "pif", "ps1", "reg", "scr", "sh", "url", "vb", "vbe", "vbs", "wsf",
        "wsh",
    ];
    // The stored name is not trusted either: only its last part counts, on every system.
    let name = o
        .text(DOC_NAME_KEY)
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    if name.is_empty() || name == "." || name == ".." {
        return Err("The document has no name".into());
    }
    let extension = name.rsplit_once('.').map_or("", |(_, e)| e).to_lowercase();
    if PROGRAMS.contains(&extension.trim_end()) {
        return Err(format!("{name} is a program and is not opened from here"));
    }
    let data = embedded_bytes(o).ok_or("The document has no content")?;
    let folder = dir.join(format!("seized-document-{}", o.id.0));
    std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let path = folder.join(name);
    std::fs::write(&path, data).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

/// What a link is (HPRT-010).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkKind {
    Accessory,
    Alternative,
    /// An accessory list attached as one accessory (HLIB-035).
    List,
}

impl LinkKind {
    pub fn key(self) -> &'static str {
        match self {
            LinkKind::Accessory => "accessory",
            LinkKind::Alternative => "alternative",
            LinkKind::List => "list",
        }
    }
}

fn link_kind(o: &Object) -> Option<LinkKind> {
    match o.text(LINK_KIND_KEY) {
        "accessory" => Some(LinkKind::Accessory),
        "alternative" => Some(LinkKind::Alternative),
        "list" => Some(LinkKind::List),
        _ => None,
    }
}

/// The links of kind `k` under `owner` (a part or an accessory list).
pub fn links(doc: &Document, owner: ObjectId, k: LinkKind) -> Vec<&Object> {
    doc.children(owner)
        .filter(|o| o.class == LINK_CLASS && link_kind(o) == Some(k))
        .collect()
}

fn by_number<'a>(doc: &'a Document, number: &str, variant: &str) -> Option<&'a Object> {
    doc.of_class(parts::CLASS)
        .find(|p| parts::Part(p).number() == number && parts::Part(p).variant() == variant)
}

/// Add accessory (HPRT-010): `number`/`variant` under `owner`, mandatory, with `amount` (a
/// count or a length).
pub fn add_accessory(
    doc: &Document,
    owner: ObjectId,
    number: &str,
    variant: &str,
    amount: &str,
) -> Result<(ObjectId, Change), String> {
    if by_number(doc, number, variant).is_none() {
        return Err(format!("The library has no part {number}"));
    }
    Ok(link(owner, LinkKind::Accessory, number, variant, amount))
}

fn link(
    owner: ObjectId,
    k: LinkKind,
    number: &str,
    variant: &str,
    amount: &str,
) -> (ObjectId, Change) {
    let mut o = Object::new(LINK_CLASS);
    o.parent = Some(owner);
    for (key, v) in [
        (LINK_KIND_KEY, k.key()),
        (LINK_NUMBER_KEY, number),
        (LINK_VARIANT_KEY, variant),
        (LINK_AMOUNT_KEY, amount),
    ] {
        o.props.insert_raw(key, 0, Value::Text(v.trim().into()));
    }
    o.props.insert_raw(LINK_MANDATORY_KEY, 0, Value::Bool(true));
    o.props
        .insert_raw(LINK_GRAPHICAL_KEY, 0, Value::Bool(false));
    (o.id, Change::Insert(o))
}

/// Add alternative (HPRT-010): only a part of the main part's type.
pub fn add_alternative(
    doc: &Document,
    part: ObjectId,
    number: &str,
    variant: &str,
) -> Result<(ObjectId, Change), String> {
    let main = doc.get(part).ok_or("No such part")?;
    let alt = by_number(doc, number, variant)
        .ok_or_else(|| format!("The library has no part {number}"))?;
    if hl::item_type(alt) != hl::item_type(main) {
        return Err(format!(
            "{number} is no {} and cannot be an alternative",
            hl::item_type(main).map_or("supported", |t| t.label())
        ));
    }
    Ok(link(part, LinkKind::Alternative, number, variant, ""))
}

/// The change setting accessory link `id`'s amount (HPRT-010): a count, or a length.
pub fn set_link_amount(id: ObjectId, amount: &str) -> Result<Change, String> {
    use crate::units::{Quantity, UnitGroup};
    let t = amount.trim();
    let count = t.parse::<u32>().is_ok_and(|n| n > 0);
    let length = Quantity::parse(UnitGroup::Length, t, None).is_ok_and(|q| q.base > 0.0);
    // A bare number with decimals is no count and names no unit.
    if !count && (!length || t.replace(',', ".").parse::<f64>().is_ok()) {
        return Err(format!("{t} is no count and no length such as 150 mm"));
    }
    Ok(Change::set(id, LINK_AMOUNT_KEY, Value::Text(t.into())))
}

/// Create accessory list (HLIB-035): named by at most 40 characters, unique.
pub fn add_list(doc: &Document, root: ObjectId, name: &str) -> Result<(ObjectId, Change), String> {
    let n = name.trim();
    if n.is_empty() {
        return Err("An accessory list needs a name".into());
    }
    if n.chars().count() > LIST_NAME_MAX {
        return Err(format!(
            "An accessory list name has at most {LIST_NAME_MAX} characters"
        ));
    }
    if lists(doc).iter().any(|l| l.text(LIST_NAME_KEY) == n) {
        return Err(format!("There is an accessory list {n} already"));
    }
    let mut o = Object::new(LIST_CLASS);
    o.parent = Some(root);
    o.props.insert_raw(LIST_NAME_KEY, 0, Value::Text(n.into()));
    Ok((o.id, Change::Insert(o)))
}

/// The library's accessory lists.
pub fn lists(doc: &Document) -> Vec<&Object> {
    doc.of_class(LIST_CLASS).collect()
}

/// A list's members that are not in the library (HLIB-035: flagged, never placed).
pub fn missing_members(doc: &Document, list: ObjectId) -> Vec<&Object> {
    links(doc, list, LinkKind::Accessory)
        .into_iter()
        .filter(|m| by_number(doc, m.text(LINK_NUMBER_KEY), m.text(LINK_VARIANT_KEY)).is_none())
        .collect()
}

/// Attach accessory list `list` to part `part` (HLIB-035).
pub fn attach_list(
    doc: &Document,
    part: ObjectId,
    list: ObjectId,
) -> Result<(ObjectId, Change), String> {
    let l = doc
        .get(list)
        .filter(|o| o.class == LIST_CLASS)
        .ok_or("No such accessory list")?;
    Ok(link(part, LinkKind::List, l.text(LIST_NAME_KEY), "", ""))
}

/// The accessories placing part `part` places (HLIB-035): its own, and each member of its
/// accessory lists individually, missing members left out.
pub fn placed_accessories(doc: &Document, part: ObjectId) -> Vec<&Object> {
    let mut out = links(doc, part, LinkKind::Accessory);
    for l in links(doc, part, LinkKind::List) {
        if let Some(list) = lists(doc)
            .into_iter()
            .find(|x| x.text(LIST_NAME_KEY) == l.text(LINK_NUMBER_KEY))
        {
            let missing: Vec<ObjectId> =
                missing_members(doc, list.id).iter().map(|m| m.id).collect();
            out.extend(
                links(doc, list.id, LinkKind::Accessory)
                    .into_iter()
                    .filter(|m| !missing.contains(&m.id)),
            );
        }
    }
    out
}

/// The part numbers part `part` links to as accessories (HLIB-036's linked parts).
pub fn accessory_numbers(doc: &Document, part: ObjectId) -> Vec<String> {
    placed_accessories(doc, part)
        .iter()
        .map(|l| l.text(LINK_NUMBER_KEY).to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::harness_library::ItemType;
    use crate::harness_part as hp;

    fn library() -> (Session, ObjectId) {
        crate::harness_part::test_library::library_named(&[
            ("Connectors", ItemType::Connector),
            ("Seals", ItemType::CavitySeal),
        ])
    }

    fn item(s: &mut Session, root: ObjectId, t: ItemType, n: &str, cat: &str) -> ObjectId {
        let data = hp::NewItem {
            number: n.into(),
            category: cat.into(),
            ..hp::NewItem::default()
        };
        let (id, c) = hp::new_item(&s.doc, root, t, &data).unwrap();
        s.commit_system("new", vec![c]).unwrap();
        id
    }

    #[test]
    fn variants_are_numbered_from_1_with_short_unique_identifiers() {
        let (mut s, root) = library();
        let a = item(&mut s, root, ItemType::Connector, "C-1", "Connectors");
        let (_, g) = crate::harness_pins::add_group(&s.doc, a, None).unwrap();
        s.commit_system("g", g).unwrap();
        // T10.17 AC: a new variant is "1", with its parts below copied.
        let (v, ch) = new_variant(&s.doc, a).unwrap();
        s.commit_system("v", ch).unwrap();
        let o = s.doc.get(v).unwrap();
        assert_eq!(parts::Part(o).variant(), "1");
        assert_eq!(parts::Part(o).number(), "C-1");
        assert_eq!(s.doc.children(v).count(), s.doc.children(a).count());
        // T10.17 AC: a 4-character or duplicate identifier is refused.
        assert!(set_variant(&s.doc, v, "ABCD").is_err());
        assert!(set_variant(&s.doc, a, "1").is_err());
        assert!(set_variant(&s.doc, v, "B2").is_ok());
        assert_eq!(variants(&s.doc, o).len(), 2);
    }

    #[test]
    fn free_properties_documents_accessories_and_lists() {
        let (mut s, root) = library();
        let a = item(&mut s, root, ItemType::Connector, "C-1", "Connectors");
        let b = item(&mut s, root, ItemType::Connector, "C-2", "Connectors");
        let seal = item(&mut s, root, ItemType::CavitySeal, "S-1", "Seals");
        // Free properties of their types.
        let o = s.doc.get(a).unwrap().clone();
        let date = Free {
            name: "Approved".into(),
            kind: FreeType::Date,
            value: "2026-11-23".into(),
            unit: String::new(),
            edited: false,
        };
        assert!(
            set_free_properties(
                &o,
                &[Free {
                    value: "23.11.".into(),
                    unit: String::new(),
                    edited: false,
                    ..date.clone()
                }]
            )
            .is_err()
        );
        let c = set_free_properties(&o, std::slice::from_ref(&date)).unwrap();
        s.commit_system("free", vec![c]).unwrap();
        assert_eq!(free_properties(s.doc.get(a).unwrap()), vec![date]);
        assert!(free_texts(s.doc.get(a).unwrap()).contains(&"2026-11-23".to_string()));
        // T10.17 AC: a date free property and a tag find the part in the navigator.
        s.commit_system(
            "tag",
            vec![Change::set(
                a,
                crate::harness_navigator::TAGS_KEY,
                Value::Text("Doors".into()),
            )],
        )
        .unwrap();
        let q = crate::harness_navigator::Query {
            search: "2026-11-23".into(),
            tag: "doors".into(),
            ..Default::default()
        };
        let fmt = crate::value::DisplayFormat::new(
            crate::value::Lang::new("en"),
            crate::value::Lang::new("en"),
        );
        assert_eq!(crate::harness_navigator::run(&s.doc, &q, &fmt), vec![a]);
        // Documents of each kind.
        let (_, c1) =
            add_document(a, DocKind::Linked, "/net/docs/c1.pdf", None, "Drawing").unwrap();
        let (_, c2) = add_document(a, DocKind::Embedded, "sheet.txt", Some(b"data"), "").unwrap();
        let (_, c3) = add_document(a, DocKind::Web, "https://example.com/c1", None, "").unwrap();
        assert!(add_document(a, DocKind::Web, "example.com", None, "").is_err());
        s.commit_system("docs", vec![c1, c2, c3]).unwrap();
        let docs = documents(&s.doc, a);
        assert_eq!(docs.len(), 3);
        let emb = docs
            .iter()
            .find(|d| d.text(DOC_KIND_KEY) == "embedded")
            .unwrap();
        assert_eq!(embedded_bytes(emb).unwrap(), b"data");
        // T10.17 AC: an accessory of 150 mm; an alternative of another type is refused.
        let (acc, c) = add_accessory(&s.doc, a, "S-1", "", "150 mm").unwrap();
        s.commit_system("acc", vec![c]).unwrap();
        assert_eq!(s.doc.get(acc).unwrap().text(LINK_AMOUNT_KEY), "150 mm");
        assert!(add_alternative(&s.doc, a, "S-1", "").is_err());
        assert!(add_alternative(&s.doc, a, "C-2", "").is_ok());
        // T10.17 AC: a 41-character list name is rejected; members placed singly, a missing
        // one flagged and left out.
        assert!(add_list(&s.doc, root, &"x".repeat(41)).is_err());
        let (l, c) = add_list(&s.doc, root, "Seal kit").unwrap();
        s.commit_system("list", vec![c]).unwrap();
        let (_, m1) = add_accessory(&s.doc, l, "S-1", "", "2").unwrap();
        let (_, m2) = link(l, LinkKind::Accessory, "S-9", "", "1");
        s.commit_system("members", vec![m1, m2]).unwrap();
        assert_eq!(missing_members(&s.doc, l).len(), 1);
        let (_, c) = attach_list(&s.doc, b, l).unwrap();
        s.commit_system("attach", vec![c]).unwrap();
        assert_eq!(accessory_numbers(&s.doc, b), vec!["S-1".to_string()]);
        let _ = seal;
    }
}
