//! Revisions of harness documents (T10.73, ADR-0168; spec HPRJ-014, HPRJ-015): read-only
//! snapshots in a revision node below the revised document, a 3D document revised together
//! with the drawings and reports derived from it, minor versions counted on, and promoting a
//! revised document to an editable one.

use std::collections::HashSet;

use crate::command::Change;
use crate::harness_nailboard as nb;
use crate::harness_project::{self as hpj, CopyOf, DocKind};
use crate::harness_report_content as content;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

pub const CLASS: &str = "harness_revision";
/// How many revisions a document has made (HPRJ-014: the next one's minor version).
pub const MADE_KEY: &str = "harness_document.revisions_made";

/// The revision node object `id` is in or is, if any.
pub fn revision_of(doc: &Document, id: ObjectId) -> Option<&Object> {
    let mut cur = doc.get(id);
    while let Some(o) = cur {
        if o.class == CLASS {
            return Some(o);
        }
        cur = o.parent.and_then(|p| doc.get(p));
    }
    None
}

/// Whether object `id` is part of a revision (HPRJ-014).
pub fn in_revision(doc: &Document, id: ObjectId) -> bool {
    revision_of(doc, id).is_some()
}

/// Document `document`'s revision nodes, in stored order.
pub fn revisions(doc: &Document, document: ObjectId) -> Vec<&Object> {
    doc.children(document)
        .filter(|o| o.class == CLASS)
        .collect()
}

/// The revised documents of revision node `revision`.
pub fn documents(doc: &Document, revision: ObjectId) -> Vec<&Object> {
    doc.children(revision)
        .filter(|o| o.class == hpj::DOCUMENT_CLASS)
        .collect()
}

/// The drawings and reports derived from 3D document `document` (HPRJ-014): those of its
/// variant whose sources name it.
pub fn derived(doc: &Document, document: ObjectId) -> Vec<&Object> {
    let Some(variant) = doc.get(document).and_then(|d| d.parent) else {
        return Vec::new();
    };
    [DocKind::Nailboard, DocKind::CableDrawing, DocKind::Report]
        .into_iter()
        .flat_map(|k| hpj::documents(doc, variant, k))
        .filter(|d| {
            nb::sources(d).iter().any(|s| s.document == document)
                || crate::harness_reports::sources(d)
                    .iter()
                    .any(|s| s.document == document)
        })
        .collect()
}

/// Create revision (HPRJ-014): a revision node below `document` named after it with the next
/// version, `[1.0]` first, holding a copy of it and, for a 3D document, of every drawing and
/// report derived from it, all named with the version. The revised drawings describe the
/// revised 3D document and are as current as the originals were. Returns the node.
pub fn create(
    doc: &Document,
    document: ObjectId,
    creator: &str,
    now: i64,
) -> Result<(ObjectId, Vec<Change>), String> {
    let d = doc
        .get(document)
        .filter(|o| o.class == hpj::DOCUMENT_CLASS)
        .ok_or("Only a document is revised")?;
    let k = hpj::kind(d).ok_or("Only a document is revised")?;
    if k == DocKind::Attached {
        return Err("An attached document has no revisions".into());
    }
    if in_revision(doc, document) {
        return Err("A revision is not revised again".into());
    }
    let made = d.get(MADE_KEY).and_then(Value::as_int).unwrap_or(0);
    let suffix = format!("[1.{made}]");
    let mut node = Object::new(CLASS);
    node.parent = Some(document);
    for (key, v) in [
        (
            hpj::NAME_KEY,
            Value::Text(format!("{}{suffix}", d.text(hpj::NAME_KEY))),
        ),
        (hpj::CREATOR_KEY, Value::Text(creator.into())),
        (hpj::CREATED_KEY, Value::DateTime(now)),
        (hpj::MODIFIED_KEY, Value::DateTime(now)),
    ] {
        node.props.insert_raw(key, 0, v);
    }
    let node_id = node.id;
    let mut roots = vec![d];
    if k.is_3d() {
        roots.extend(derived(doc, document));
    }
    let nodes: Vec<CopyOf> = roots
        .iter()
        .map(|o| CopyOf {
            id: o.id,
            parent: Some(node_id),
            name: format!("{}{suffix}", o.text(hpj::NAME_KEY)),
        })
        .collect();
    let (ids, mut copies) = hpj::copy_nodes(doc, &nodes);
    for c in &mut copies {
        if let Change::Insert(o) = c
            && ids.contains(&o.id)
        {
            o.props.remove(MADE_KEY, 0);
        }
    }
    // A revised drawing or report names the revised 3D document now: its signature or content
    // is taken again from that, so it is current exactly when its original was.
    let mut planned = doc.clone();
    crate::command::apply_raw(&mut planned, copies.clone());
    for (old, new) in roots.iter().zip(&ids) {
        let Some(copy) = planned.get(*new) else {
            continue;
        };
        let (key, value) = if hpj::kind(copy) == Some(DocKind::Report) {
            // A report names documents, which have other names now.
            if content::outdated(doc, old) {
                continue;
            }
            (content::CONTENT_KEY, content::text(&planned, copy))
        } else if hpj::is_drawing(copy) && !nb::outdated(doc, old) {
            (nb::SIGNATURE_KEY, nb::current_signature(&planned, copy))
        } else {
            continue;
        };
        for c in &mut copies {
            if let Change::Insert(o) = c
                && o.id == *new
            {
                o.props.insert_raw(key, 0, Value::Text(value.clone()));
            }
        }
    }
    let mut out = vec![Change::Insert(node)];
    out.extend(copies);
    out.push(Change::set(document, MADE_KEY, Value::Int(made + 1)));
    Ok((node_id, out))
}

/// A revised document's name without its version: `Workspace 1` of `Workspace 1[1.0]`.
pub fn base_name(name: &str) -> &str {
    match name.rfind('[') {
        Some(i) if name.ends_with(']') => &name[..i],
        _ => name,
    }
}

/// `<base>_<n>` with the first `n` from 1 no document of `kind` below `parent` is named
/// (HPRJ-015, HPRJ-049).
pub fn indexed_name(doc: &Document, parent: ObjectId, kind: DocKind, base: &str) -> String {
    let taken: Vec<String> = hpj::documents(doc, parent, kind)
        .iter()
        .map(|d| d.text(hpj::NAME_KEY).to_lowercase())
        .collect();
    let by = crate::harness_prefs::naming().index;
    (1..)
        .map(|n| format!("{base}{by}{n}"))
        .find(|c| !taken.contains(&c.to_lowercase()))
        .expect("a free name")
}

/// The variant a revised document belongs to: its revision node's document's.
fn variant_of(doc: &Document, revision: &Object) -> Option<ObjectId> {
    let original = doc.get(revision.parent?)?;
    original.parent
}

/// Promote (HPRJ-015): an editable copy of revised document `id` in its variant's group of
/// its kind, named `<name>_<n>` without the version. The revision stays. Returns the copy.
pub fn promote(doc: &Document, id: ObjectId) -> Result<(ObjectId, Vec<Change>), String> {
    let d = doc
        .get(id)
        .filter(|o| o.class == hpj::DOCUMENT_CLASS)
        .ok_or("Only a revised document is promoted")?;
    let r = revision_of(doc, id).ok_or("Only a revised document is promoted")?;
    let k = hpj::kind(d).ok_or("Only a revised document is promoted")?;
    let variant = variant_of(doc, r).ok_or("The revision's document is gone")?;
    let name = indexed_name(doc, variant, k, base_name(d.text(hpj::NAME_KEY)));
    let (ids, out) = hpj::copy_nodes(
        doc,
        &[CopyOf {
            id,
            parent: Some(variant),
            name,
        }],
    );
    Ok((ids[0], out))
}

/// Restore (HPRJ-018): document `id` as its latest revision has it. The document stays the
/// same object, so drawings and hub links still name it; what it holds and its page are
/// replaced by copies of the revision's. Its name and its revisions stay.
pub fn restore(doc: &Document, id: ObjectId) -> Result<Vec<Change>, String> {
    let d = doc.get(id).ok_or("No such document")?;
    let revised = revisions(doc, id)
        .last()
        .and_then(|r| {
            documents(doc, r.id)
                .into_iter()
                .find(|c| hpj::kind(c) == hpj::kind(d))
        })
        .ok_or("The document has no revision to restore")?;
    let (ids, copies) = hpj::copy_nodes(
        doc,
        &[CopyOf {
            id: revised.id,
            parent: d.parent,
            name: d.text(hpj::NAME_KEY).to_string(),
        }],
    );
    let (copy, to_original) = (ids[0], [(ids[0].to_string(), id)].into());
    let mut out = Vec::new();
    for c in doc.children(id).filter(|c| c.class != CLASS) {
        out.extend(crate::command::remove_subtree(doc, c.id));
    }
    if let Some(page) = hpj::page_of(doc, id) {
        out.extend(crate::command::remove_subtree(doc, page));
    }
    for c in copies {
        let Change::Insert(mut o) = c else { continue };
        crate::object::remap_ids(&mut o, &to_original);
        if o.id != copy {
            if o.parent == Some(copy) {
                o.parent = Some(id);
            }
            out.push(Change::Insert(o));
            continue;
        }
        let set = |key: &str, slot: u16, value: Option<Value>| Change::SetProp {
            id,
            key: key.into(),
            slot,
            value,
        };
        out.extend(
            d.props
                .iter()
                .filter(|(k, n, _)| *k != MADE_KEY && o.props.get(k, *n).is_none())
                .map(|(k, n, _)| set(k, n, None)),
        );
        out.extend(
            o.props
                .iter()
                .filter(|(k, n, v)| d.props.get(k, *n) != Some(*v))
                .map(|(k, n, v)| set(k, n, Some(v.clone()))),
        );
    }
    Ok(out)
}

/// ADR-0168: a revision is read-only. Refused are a property change on anything in a
/// revision or on a revised drawing's page and its elements, and an insert below a revised
/// document or such a page. Removals pass (deleting revisions, undoing), and so does an
/// insert directly below a revision node, the undo of deleting one revised document.
pub fn guard(doc: &Document, changes: &[Change]) -> Result<(), String> {
    if doc.of_class(CLASS).next().is_none() {
        return Ok(());
    }
    let pages: HashSet<ObjectId> = doc
        .of_class(CLASS)
        .flat_map(|r| documents(doc, r.id))
        .filter_map(|d| hpj::page_of(doc, d.id))
        .collect();
    let locked = |id: ObjectId| {
        let mut cur = doc.get(id);
        while let Some(o) = cur {
            if o.class == CLASS || pages.contains(&o.id) {
                return true;
            }
            cur = o.parent.and_then(|p| doc.get(p));
        }
        false
    };
    let refused = changes.iter().any(|c| match c {
        Change::SetProp { id, .. } => locked(*id),
        Change::Insert(o) => o
            .parent
            .is_some_and(|p| doc.get(p).is_some_and(|q| q.class != CLASS) && locked(p)),
        _ => false,
    });
    if refused {
        Err("A revision is read-only: promote it to change it".into())
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;

    #[test]
    fn restore_brings_a_document_back_to_its_latest_revision() {
        // HPRJ-018: the document stays itself, with what its revision holds.
        let (mut doc, n, _, ws, _) = board();
        let (_, cs) = create(&doc, ws, "ada", 5).unwrap();
        assert!(restore(&doc, n).is_err(), "a drawing without a revision");
        apply_raw(&mut doc, cs);
        let paths = |doc: &Document| {
            let of = |o: &&Object| o.class == crate::harness_doc::PATH_CLASS;
            doc.children(ws)
                .filter(of)
                .map(|o| o.id)
                .collect::<Vec<_>>()
        };
        let before = paths(&doc);
        assert!(!before.is_empty());
        let name = doc.get(ws).unwrap().text(hpj::NAME_KEY).to_string();
        let mut out: Vec<Change> = Vec::new();
        for p in &before {
            out.extend(crate::command::remove_subtree(&doc, *p));
        }
        out.push(Change::set(
            ws,
            hpj::DESCRIPTION_KEY,
            Value::Text("spoilt".into()),
        ));
        apply_raw(&mut doc, out);
        assert!(paths(&doc).is_empty());
        let cs = restore(&doc, ws).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(paths(&doc).len(), before.len());
        let d = doc.get(ws).unwrap();
        assert_eq!(d.text(hpj::NAME_KEY), name);
        assert_eq!(d.text(hpj::DESCRIPTION_KEY), "");
        assert_eq!(revisions(&doc, ws).len(), 1);
        assert_eq!(derived(&doc, ws).len(), 1);
    }

    /// The nailboard of `harness_board`'s tests, with its workspace, in a variant.
    fn board() -> (Document, ObjectId, ObjectId, ObjectId, ObjectId) {
        let (mut doc, n, page, ws, b) = crate::harness_board::tests::board();
        let root = doc
            .of_class(crate::props::class::PROJECT)
            .find(|o| o.parent.is_none())
            .unwrap()
            .id;
        let mut v = Object::new(hpj::VARIANT_CLASS);
        v.parent = Some(root);
        let vid = v.id;
        doc.insert(v);
        for d in [n, ws] {
            doc.get_mut(d).unwrap().parent = Some(vid);
            doc.get_mut(d)
                .unwrap()
                .props
                .insert_raw(hpj::NAME_KEY, 0, Value::Text("Doc".into()));
        }
        (doc, n, page, ws, b)
    }

    #[test]
    fn a_workspace_is_revised_with_its_nailboard_and_versions_count_on() {
        // HPRJ-014 AC.
        let (mut doc, n, page, ws, _) = board();
        assert!(!nb::outdated(&doc, doc.get(n).unwrap()));
        let (r, cs) = create(&doc, ws, "ada", 7).unwrap();
        apply_raw(&mut doc, cs);
        let revised = documents(&doc, r);
        assert_eq!(revised.len(), 2);
        let ws_name = doc.get(ws).unwrap().text(hpj::NAME_KEY).to_string();
        assert_eq!(
            doc.get(r).unwrap().text(hpj::NAME_KEY),
            format!("{ws_name}[1.0]")
        );
        assert!(
            revised
                .iter()
                .all(|d| d.text(hpj::NAME_KEY).ends_with("[1.0]"))
        );
        // The revised nailboard draws the revised workspace on a page of its own, current.
        let rnb = revised
            .iter()
            .find(|d| hpj::kind(d) == Some(DocKind::Nailboard))
            .unwrap();
        let rws = revised
            .iter()
            .find(|d| hpj::kind(d) == Some(DocKind::Workspace))
            .unwrap();
        assert!(nb::sources(rnb).iter().all(|s| s.document == rws.id));
        let rpage = hpj::page_of(&doc, rnb.id).unwrap();
        assert_ne!(rpage, page);
        assert!(!crate::graphics::elements(&doc, rpage).is_empty());
        assert!(!nb::outdated(&doc, rnb));
        // Read-only: nothing below the revision changes, nothing is drawn on its page.
        let (rnb, rws) = (rnb.id, rws.id);
        let rename = Change::set(rws, hpj::NAME_KEY, Value::Text("X".into()));
        assert!(guard(&doc, &[rename]).is_err());
        let (_, draw) = crate::graphics::new_element(
            rpage,
            seized_geom::Shape::Line {
                a: seized_geom::pt(0.0, 0.0),
                b: seized_geom::pt(1.0, 1.0),
            },
        );
        assert!(guard(&doc, &[draw]).is_err());
        assert!(
            guard(
                &doc,
                &[Change::set(ws, hpj::NAME_KEY, Value::Text("Y".into()))]
            )
            .is_ok()
        );
        // Delete and revise again: [1.1]; the deleted revision's page goes with it.
        let del = hpj::delete_node(&doc, r);
        guard(&doc, &del).unwrap();
        apply_raw(&mut doc, del);
        assert!(doc.get(rpage).is_none() && doc.get(rnb).is_none());
        let (r2, cs) = create(&doc, ws, "ada", 8).unwrap();
        apply_raw(&mut doc, cs);
        assert!(doc.get(r2).unwrap().text(hpj::NAME_KEY).ends_with("[1.1]"));
        assert!(create(&doc, documents(&doc, r2)[0].id, "ada", 9).is_err());
    }

    #[test]
    fn a_promoted_revision_is_an_editable_copy_and_the_revision_stays() {
        // HPRJ-015 AC.
        let (mut doc, _, _, ws, _) = board();
        let (r, cs) = create(&doc, ws, "ada", 7).unwrap();
        apply_raw(&mut doc, cs);
        let rws = documents(&doc, r)
            .into_iter()
            .find(|d| hpj::kind(d) == Some(DocKind::Workspace))
            .unwrap()
            .id;
        let (p, cs) = promote(&doc, rws).unwrap();
        guard(&doc, &cs).unwrap();
        apply_raw(&mut doc, cs);
        let variant = doc.get(ws).unwrap().parent.unwrap();
        let base = doc.get(ws).unwrap().text(hpj::NAME_KEY).to_string();
        let promoted = doc.get(p).unwrap();
        assert_eq!(promoted.parent, Some(variant));
        assert_eq!(promoted.text(hpj::NAME_KEY), format!("{base}_1"));
        assert!(!in_revision(&doc, p));
        assert!(doc.get(rws).is_some());
        let rename = Change::set(p, hpj::NAME_KEY, Value::Text("Mine".into()));
        assert!(guard(&doc, &[rename]).is_ok());
        assert!(promote(&doc, ws).is_err());
        assert_eq!(base_name("Nailboard 1[1.3]"), "Nailboard 1");
        assert_eq!(base_name("Plain"), "Plain");
    }
}
