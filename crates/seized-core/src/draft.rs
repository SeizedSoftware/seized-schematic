//! Edits in the making (T14.22, ADR-0277): a dialog changes a copy of the document, so
//! everything derived shows as it will be, and stores what it changed as one step on OK.

use crate::command::Change;
use crate::object::{Document, ObjectId};

/// A copy of a document with the changes made to it, as few as lead there.
#[derive(Debug, Clone)]
pub struct Draft {
    doc: Document,
    changes: Vec<Change>,
}

/// Two drafts of one document are the same when the same was changed.
impl PartialEq for Draft {
    fn eq(&self, other: &Draft) -> bool {
        self.changes == other.changes
    }
}

impl Draft {
    pub fn new(doc: &Document) -> Draft {
        Draft {
            doc: doc.clone(),
            changes: Vec::new(),
        }
    }

    /// The document as it will be.
    pub fn doc(&self) -> &Document {
        &self.doc
    }

    pub fn apply(&mut self, changes: impl IntoIterator<Item = Change>) {
        for c in changes {
            crate::compress::apply_to(&mut self.doc, &c);
            self.record(c);
        }
    }

    /// Everything applied, in order.
    pub fn into_changes(self) -> Vec<Change> {
        self.changes
    }

    /// The changes from `doc`, the document the draft was made of, to the draft.
    pub fn changes(&self, doc: &Document) -> Vec<Change> {
        self.changes
            .iter()
            .filter(|c| match c {
                Change::SetProp {
                    id,
                    key,
                    slot,
                    value,
                } => doc
                    .get(*id)
                    .is_none_or(|o| o.props.get(key, *slot) != value.as_ref()),
                Change::SetParent { id, parent } => {
                    doc.get(*id).is_none_or(|o| o.parent != *parent)
                }
                _ => true,
            })
            .cloned()
            .collect()
    }

    fn inserted(&self, id: ObjectId) -> Option<usize> {
        self.changes
            .iter()
            .position(|c| matches!(c, Change::Insert(o) if o.id == id))
    }

    /// Adds `c`, taking back what it makes pointless: a field typed in letter by letter is
    /// one change, and an object added and removed again none.
    fn record(&mut self, c: Change) {
        let id = c.target();
        if let Some(at) = self.inserted(id) {
            match self.doc.get(id) {
                Some(now) => self.changes[at] = Change::Insert(now.clone()),
                None => {
                    self.changes.remove(at);
                }
            }
            return;
        }
        match &c {
            Change::SetProp { key, slot, .. } => self.changes.retain(|x| {
                !matches!(x, Change::SetProp { id: i, key: k, slot: s, .. }
                    if *i == id && k == key && s == slot)
            }),
            Change::SetParent { .. } => self
                .changes
                .retain(|x| !matches!(x, Change::SetParent { id: i, .. } if *i == id)),
            Change::Remove(_) => self.changes.retain(|x| x.target() != id),
            Change::Insert(_) => {}
        }
        self.changes.push(c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::Object;
    use crate::value::Value;

    #[test]
    fn a_draft_keeps_as_few_changes_as_lead_to_it() {
        let mut doc = Document::new();
        let mut o = Object::new("a");
        o.props.insert_raw("k", 0, Value::Int(1));
        let id = o.id;
        doc.insert(o);
        let mut d = Draft::new(&doc);
        for n in [2, 3, 4] {
            d.apply([Change::set(id, "k", Value::Int(n))]);
        }
        assert_eq!(d.changes(&doc), [Change::set(id, "k", Value::Int(4))]);
        assert_eq!(doc.get(id).unwrap().get("k"), Some(&Value::Int(1)));
        d.apply([Change::set(id, "k", Value::Int(1))]);
        assert!(d.changes(&doc).is_empty(), "back to what it was");
        let new = Object::new("b");
        let n = new.id;
        d.apply([Change::Insert(new), Change::set(n, "k", Value::Int(5))]);
        let [Change::Insert(o)] = &d.changes(&doc)[..] else {
            panic!("one insertion")
        };
        assert_eq!(o.get("k"), Some(&Value::Int(5)));
        d.apply([Change::Remove(n), Change::Remove(id)]);
        assert_eq!(d.changes(&doc), [Change::Remove(id)]);
    }
}
