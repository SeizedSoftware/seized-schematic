//! Selecting elements in the graphical editor (T2.11; spec GED-023): click, Ctrl+click,
//! window (left to right: wholly inside; right to left: also partly inside), select all.
//!
//! The element selection belongs to one page and is separate from the page selection of the
//! navigator, which page commands work on.

use indexmap::IndexSet;
use seized_core::object::ObjectId;
use seized_geom::{Point, Rect};

use crate::state::AppState;

/// Selected elements and the page they are on.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ElementSelection {
    pub page: Option<ObjectId>,
    pub ids: IndexSet<ObjectId>,
}

impl ElementSelection {
    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    pub fn clear(&mut self) {
        self.ids.clear();
    }

    /// Starts over on `page` when the selection was on another one.
    pub(crate) fn on_page(&mut self, page: ObjectId) {
        if self.page != Some(page) {
            self.ids.clear();
            self.page = Some(page);
        }
    }

    pub fn contains(&self, id: ObjectId) -> bool {
        self.ids.contains(&id)
    }
}

impl AppState {
    /// The elements picking element `id` picks (GED-025, GED-028): its whole group with
    /// Grouping on (unless `single`, Shift), its block always, else itself.
    fn picked_with(&self, id: ObjectId, single: bool) -> Vec<ObjectId> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return vec![id];
        };
        let grouping = self.settings.bool(seized_core::groups::GROUPING_SETTING) && !single;
        seized_core::groups::members(doc, seized_core::groups::unit_of(doc, id, grouping))
    }

    /// A click at `p` (mm) on `page`: selects the element hit, with its group or block (only
    /// it, or toggled with Ctrl; `single`, Shift, bypasses groups); a click on nothing clears
    /// the selection, unless Ctrl is held.
    pub fn select_at(&mut self, page: ObjectId, p: Point, tol: f64, toggle: bool, single: bool) {
        let hit = self
            .page_content(page)
            .and_then(|c| c.hit(p, tol).map(|it| it.id));
        let picked = hit.map(|id| self.picked_with(id, single));
        let sel = &mut self.element_selection;
        sel.on_page(page);
        match (picked, toggle) {
            (Some(ids), true) => {
                if ids.iter().all(|id| sel.ids.contains(id)) {
                    for id in &ids {
                        sel.ids.shift_remove(id);
                    }
                } else {
                    sel.ids.extend(ids);
                }
            }
            (Some(ids), false) => sel.ids = ids.into_iter().collect(),
            (None, true) => {}
            (None, false) => sel.clear(),
        }
    }

    /// Selects the objects of the reference's type (EDT-043): the reference is the element
    /// under the pointer, else the first selected. With several selected (an area chosen
    /// first) it keeps those of its type; otherwise it takes all of them on the page. How
    /// many are selected.
    pub fn select_same_type(&mut self) -> Result<usize, String> {
        use crate::property_panel::object_type;
        let page = self.selected_page.ok_or("no page is open")?;
        let hovered = self
            .editor_pointer
            .filter(|(p, _)| *p == page)
            .and_then(|(_, at)| {
                self.page_content(page)
                    .and_then(|c| c.hit(at, 1.0).map(|it| it.id))
            });
        let selected: Vec<ObjectId> = if self.element_selection.page == Some(page) {
            self.element_selection.ids.iter().copied().collect()
        } else {
            Vec::new()
        };
        let reference = hovered
            .filter(|h| selected.len() < 2 || selected.contains(h))
            .or_else(|| selected.first().copied())
            .ok_or("Point at an object or select one")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let kind = doc
            .get(reference)
            .map(|o| object_type(o).0)
            .ok_or("the object no longer exists")?;
        let candidates: Vec<ObjectId> = if selected.len() > 1 {
            selected
        } else {
            doc.children(page).map(|o| o.id).collect()
        };
        let same: IndexSet<ObjectId> = candidates
            .into_iter()
            .filter(|id| doc.get(*id).is_some_and(|o| object_type(o).0 == kind))
            .collect();
        let n = same.len();
        let sel = &mut self.element_selection;
        sel.on_page(page);
        sel.ids = same;
        Ok(n)
    }

    /// Window selection between two corners (GED-023): dragged left to right it takes the
    /// elements wholly inside, right to left also those partly inside. With `add` the
    /// selection grows; otherwise it is replaced.
    pub fn select_window(&mut self, page: ObjectId, from: Point, to: Point, add: bool) {
        let r = Rect::from_corners(from, to);
        let crossing = to.x < from.x;
        let found: Vec<ObjectId> = self
            .page_content(page)
            .map(|c| {
                c.items
                    .iter()
                    .filter(|it| {
                        if crossing {
                            it.outline().crosses(r)
                        } else {
                            it.outline().inside(r)
                        }
                    })
                    .map(|it| it.id)
                    .collect()
            })
            .unwrap_or_default();
        // Groups and blocks come whole: inside the window when all of them is, crossing it
        // when any of them does.
        let found_set: std::collections::HashSet<ObjectId> = found.iter().copied().collect();
        let mut picked: Vec<ObjectId> = Vec::new();
        for id in &found {
            let unit = self.picked_with(*id, false);
            if (crossing || unit.iter().all(|m| found_set.contains(m))) && !picked.contains(id) {
                picked.extend(
                    unit.into_iter()
                        .filter(|m| !picked.contains(m))
                        .collect::<Vec<_>>(),
                );
            }
        }
        let sel = &mut self.element_selection;
        sel.on_page(page);
        if !add {
            sel.clear();
        }
        sel.ids.extend(picked);
    }

    /// Ctrl+A: every element of `page`.
    pub fn select_all_elements(&mut self, page: ObjectId) {
        let all: Vec<ObjectId> = self
            .page_content(page)
            .map(|c| c.items.iter().map(|it| it.id).collect())
            .unwrap_or_default();
        let sel = &mut self.element_selection;
        sel.on_page(page);
        sel.ids = all.into_iter().collect();
    }

    /// Drops selected elements that no longer exist (undo, delete).
    pub fn prune_element_selection(&mut self) {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            self.element_selection.clear();
            return;
        };
        let gone: Vec<ObjectId> = self
            .element_selection
            .ids
            .iter()
            .filter(|id| doc.get(**id).is_none())
            .copied()
            .collect();
        for id in gone {
            self.element_selection.ids.shift_remove(&id);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::actions::tests::test_state;
    use crate::property_panel::{ALL_COMPONENTS, object_types};
    use seized_core::PageType;
    use seized_geom::pt;

    #[test]
    fn mixed_selections_choose_a_type_and_same_types_are_selected() {
        // EDT-042: a coil and two contacts selected offer coils, contacts and all
        // components to edit. EDT-043: "same type" from one contact marks both contacts.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let mut ids = Vec::new();
        for (x, number) in [(100.0, 1), (200.0, 4), (300.0, 4)] {
            ids.push(
                s.place_symbol(
                    page,
                    pt(x, 200.0),
                    "IEC_Symbol",
                    number,
                    seized_core::symbol::VariantName::A,
                )
                .unwrap(),
            );
        }
        let types = object_types(&s.session().unwrap().doc, &ids);
        let shown: Vec<(String, usize)> = types
            .iter()
            .map(|t| (t.key.clone(), t.objs.len()))
            .collect();
        assert_eq!(shown.len(), 3, "{shown:?}");
        assert_eq!(shown[0].1, 1, "the coil");
        assert_eq!(shown[1].1, 2, "the contacts");
        assert_eq!(shown[2], (ALL_COMPONENTS.to_string(), 3));
        s.open_page(page);
        s.element_selection.page = Some(page);
        s.element_selection.ids = [ids[1]].into_iter().collect();
        assert_eq!(s.select_same_type().unwrap(), 2);
        let selected: Vec<_> = s.element_selection.ids.iter().copied().collect();
        assert_eq!(selected, [ids[1], ids[2]]);
        // Within a selection only: of the coil and one contact, "same type" from the coil
        // keeps the coil.
        s.element_selection.ids = [ids[0], ids[1]].into_iter().collect();
        assert_eq!(s.select_same_type().unwrap(), 1);
        assert_eq!(s.element_selection.ids.first(), Some(&ids[0]));
    }
}
