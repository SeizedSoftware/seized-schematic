//! Export and import of workspace and workdesk documents (T10.73, ADR-0168; spec HPRJ-049):
//! a document, or a revised one, as a file of its objects and the parts they use, and a file
//! imported into a variant's group of its kind under a free indexed name.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::harness_complex::{Entry, pack_parts, unpack_parts};
use crate::harness_project::{self as hpj, DocKind};
use crate::harness_revisions as hr;
use crate::object::{Document, ObjectId};
use crate::value::Value;

pub const FORMAT_VERSION: u32 = 1;

/// A document as a file (HPRJ-049).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocumentFile {
    pub version: u32,
    pub kind: String,
    pub name: String,
    /// The document first, then everything below it, parents before children.
    pub objects: Vec<Entry>,
    pub parts: Vec<(String, String)>,
    pub library: Vec<Entry>,
}

/// Export document (HPRJ-049): 3D document `document`, or a revised one (HPRJ-014), with
/// what is below it but its revisions, and the parts it uses. A revised document is written
/// under its name without the version.
pub fn export(doc: &Document, document: ObjectId) -> Result<DocumentFile, String> {
    let d = doc
        .get(document)
        .filter(|o| o.class == hpj::DOCUMENT_CLASS)
        .ok_or("Only a document is exported")?;
    let k = hpj::kind(d)
        .filter(|k| k.is_3d())
        .ok_or("Only workspaces, workdesks and cablespaces are exported")?;
    let ids = hpj::copied(doc, document);
    let (parts, library) = pack_parts(doc, &ids)?;
    Ok(DocumentFile {
        version: FORMAT_VERSION,
        kind: k.key().to_string(),
        name: hr::base_name(d.text(hpj::NAME_KEY)).to_string(),
        objects: ids
            .iter()
            .filter_map(|i| doc.get(*i))
            .map(Entry::of)
            .collect(),
        parts,
        library,
    })
}

/// Import document (HPRJ-049): file `f` as a new document of its kind in `variant`, named
/// `<name>_<n>`, with fresh ids and the parts the project lacks stored. Refused into a group
/// the project's flavour has not (HPRJ-088). Returns the new document.
pub fn import(
    doc: &Document,
    variant: ObjectId,
    f: &DocumentFile,
) -> Result<(ObjectId, Vec<Change>), String> {
    if f.version > FORMAT_VERSION {
        return Err("The document was written by a newer version".into());
    }
    let k = DocKind::of(&f.kind)
        .filter(|k| k.is_3d())
        .ok_or("This file holds no workspace, workdesk or cablespace")?;
    if !hpj::Flavour::of(doc).groups().contains(&k) {
        return Err(format!(
            "This project has no {}",
            k.label().1.to_lowercase()
        ));
    }
    let root = f.objects.first().ok_or("The file holds no document")?;
    let mut out = unpack_parts(doc, &f.parts, &f.library)?;
    let map: HashMap<String, ObjectId> = f
        .objects
        .iter()
        .map(|e| (e.id.0.to_string(), ObjectId::new()))
        .collect();
    let new_of = |old: ObjectId| map.get(&old.0.to_string()).copied();
    let name = hr::indexed_name(doc, variant, k, &f.name);
    for e in &f.objects {
        let mut o = e.object();
        o.id = new_of(e.id).expect("every entry is mapped");
        if e.id == root.id {
            o.parent = Some(variant);
            o.props
                .insert_raw(hpj::NAME_KEY, 0, Value::Text(name.clone()));
            o.props.remove(hr::MADE_KEY, 0);
        } else {
            o.parent = e.parent.and_then(new_of);
        }
        crate::object::remap_ids(&mut o, &map);
        out.push(Change::Insert(o));
    }
    Ok((new_of(root.id).expect("the root is mapped"), out))
}

pub fn to_file(f: &DocumentFile) -> String {
    serde_json::to_string_pretty(f).expect("documents serialize")
}

pub fn from_file(text: &str) -> Result<DocumentFile, String> {
    serde_json::from_str(text).map_err(|e| format!("This is no document file: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_project::{Flavour, new_project};
    use crate::object::Object;

    #[test]
    fn an_exported_workspace_comes_back_with_an_index_and_its_own_objects() {
        // HPRJ-049 AC.
        let mut doc = Document::new();
        doc.insert(Object::new(crate::props::class::PROJECT));
        let c = new_project(&doc, &["V".to_string()], None, Flavour::Harness, "ada", 5).unwrap();
        apply_raw(&mut doc, c);
        let v = hpj::variants(&doc)[0].id;
        let ws = hpj::documents(&doc, v, DocKind::Workspace)[0].id;
        apply_raw(
            &mut doc,
            vec![Change::set(
                ws,
                hpj::NAME_KEY,
                Value::Text("Workspace_verA".into()),
            )],
        );
        let mut p = Object::new(crate::harness_doc::PLACEMENT_CLASS);
        p.parent = Some(ws);
        let mut path = Object::new(crate::harness_doc::PATH_CLASS);
        path.parent = Some(ws);
        path.props.insert_raw(
            crate::harness_paths::END_OWNER_KEYS[0],
            0,
            Value::Text(p.id.to_string()),
        );
        apply_raw(&mut doc, vec![Change::Insert(p), Change::Insert(path)]);
        let f = from_file(&to_file(&export(&doc, ws).unwrap())).unwrap();
        let (new, cs) = import(&doc, v, &f).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(
            doc.get(new).unwrap().text(hpj::NAME_KEY),
            "Workspace_verA_1"
        );
        assert_eq!(hpj::documents(&doc, v, DocKind::Workspace).len(), 2);
        let kids: Vec<_> = doc.children(new).collect();
        assert_eq!(kids.len(), 2);
        let placement = kids
            .iter()
            .find(|o| o.class == crate::harness_doc::PLACEMENT_CLASS)
            .unwrap();
        let path = kids
            .iter()
            .find(|o| o.class == crate::harness_doc::PATH_CLASS)
            .unwrap();
        assert_eq!(
            path.text(crate::harness_paths::END_OWNER_KEYS[0]),
            placement.id.to_string()
        );
        // A revision exports under the document's own name.
        let (r, cs) = hr::create(&doc, ws, "ada", 6).unwrap();
        apply_raw(&mut doc, cs);
        let revised = hr::documents(&doc, r)[0].id;
        let f = export(&doc, revised).unwrap();
        assert_eq!(f.name, "Workspace_verA");
        let (again, cs) = import(&doc, v, &f).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(
            doc.get(again).unwrap().text(hpj::NAME_KEY),
            "Workspace_verA_2"
        );
        // A report is no document file; a nailboard is not exported.
        assert!(from_file("{}").is_err());
        let (nb, c) = hpj::add_document(&doc, v, DocKind::Nailboard, "N", "ada", 5).unwrap();
        apply_raw(&mut doc, vec![c]);
        assert!(export(&doc, nb).is_err());
    }
}
