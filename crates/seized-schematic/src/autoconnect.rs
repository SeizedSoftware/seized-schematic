//! Autoconnecting in the editor (T4.1, T4.2; spec CON-001, CON-036, DEV-022, GED-019, UI-012,
//! ADR-0037): the live preview of the autoconnect lines while symbols are placed and moved;
//! quick snap, which pulls a placed symbol's connection points onto possible connection
//! lines and makes insertion points strong snap targets; the manual connection update, the
//! update on switching pages and the out-of-date markers.

use std::collections::BTreeSet;

use seized_core::connection;
use seized_core::object::ObjectId;
use seized_geom::{Point, Shape, Transform};

use crate::snap::SnapKind;
use crate::state::AppState;
use crate::tools::Tool;

/// How far quick snap pulls, in multiples of the hit tolerance.
const QUICK_SNAP_REACH: f64 = 4.0;

/// The out-of-date state of one document revision (UI-012).
#[derive(Debug, Clone, Default)]
pub(crate) struct StaleCache {
    key: Option<(ObjectId, u64)>,
    pages: BTreeSet<ObjectId>,
}

/// The layout spaces with an outdated routing path network, of one document revision and
/// duct tolerance (UI-012).
#[derive(Debug, Clone, Default)]
pub(crate) struct NetworkCache {
    key: Option<(ObjectId, u64, u64)>,
    spaces: BTreeSet<ObjectId>,
}

impl AppState {
    /// The pages with out-of-date connections, computed once per document revision.
    pub(crate) fn stale_connection_pages(&self) -> BTreeSet<ObjectId> {
        let Some(p) = self.project.as_ref() else {
            return BTreeSet::new();
        };
        let key = Some((p.root, p.session.doc.revision()));
        let mut cache = self.stale_cache.borrow_mut();
        if cache.key != key {
            cache.pages = connection::stale_pages(&p.session.doc);
            cache.key = key;
        }
        cache.pages.clone()
    }

    /// The main status bar's markers for connections (UI-012): "#" while the project has
    /// out-of-date ones, "*" while the open page has.
    pub(crate) fn connection_markers(&self) -> String {
        let stale = self.stale_connection_pages();
        let mut m = String::new();
        if !stale.is_empty() {
            m.push('#');
        }
        if self.selected_page.is_some_and(|p| stale.contains(&p)) {
            m.push('*');
        }
        m
    }

    /// The markers for routing path networks (UI-012): "~" while one of the project's layout
    /// spaces has an outdated one, "*" while the open layout space has.
    pub(crate) fn routing_markers(&self) -> String {
        let Some(p) = self.project.as_ref() else {
            return String::new();
        };
        let tolerance = self.routing_tolerance();
        let key = Some((p.root, p.session.doc.revision(), tolerance.to_bits()));
        let mut cache = self.stale_networks.borrow_mut();
        if cache.key != key {
            let doc = &p.session.doc;
            cache.spaces = doc
                .of_class(seized_core::layout_space::CLASS)
                .filter(|s| seized_core::routing3d::outdated(doc, s.id, tolerance))
                .map(|s| s.id)
                .collect();
            cache.key = key;
        }
        let mut m = String::new();
        if !cache.spaces.is_empty() {
            m.push('~');
        }
        if self
            .view3d
            .layout_space
            .is_some_and(|s| cache.spaces.contains(&s))
        {
            m.push('*');
        }
        m
    }

    /// What a manual update covers without Shift (CON-036): the whole project's
    /// out-of-date pages, or, with the user option off, the selected pages, else the pages
    /// holding the devices of the selected functions, else the open page.
    fn update_scope(&self) -> BTreeSet<ObjectId> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return BTreeSet::new();
        };
        if self.settings.bool(connection::UPDATE_PROJECT_SETTING) {
            return connection::stale_pages(doc);
        }
        let is_page = |id: &ObjectId| {
            doc.get(*id)
                .is_some_and(|o| o.class == seized_core::props::class::PAGE)
        };
        let pages: BTreeSet<ObjectId> = self.selection().into_iter().filter(is_page).collect();
        if !self.extra_selection.is_empty() && !pages.is_empty() {
            return pages;
        }
        let c = self.completion();
        let functions: Vec<ObjectId> = self
            .element_selection
            .ids
            .iter()
            .chain(&self.extra_selection)
            .copied()
            .filter(|id| {
                doc.get(*id)
                    .is_some_and(|o| o.class == seized_core::function::CLASS)
            })
            .collect();
        let mut pages = BTreeSet::new();
        for f in functions {
            for g in seized_core::function::device_of(doc, f, &c) {
                pages.extend(doc.get(g).and_then(|o| o.parent).filter(is_page));
            }
        }
        if pages.is_empty() {
            pages.extend(self.selected_page);
        }
        pages
    }

    /// The unplaced connections a manual update covers (CON-036): all of them for the
    /// whole project or with Shift, else those of the selected functions' devices.
    fn unplaced_in_scope(&self, regenerate: bool) -> Vec<ObjectId> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        if regenerate || self.settings.bool(connection::UPDATE_PROJECT_SETTING) {
            return connection::connections(doc)
                .filter(|c| seized_core::unplaced::is_unplaced(c.0))
                .map(|c| c.0.id)
                .collect();
        }
        let c = self.completion();
        let devices: Vec<ObjectId> = self
            .element_selection
            .ids
            .iter()
            .chain(&self.extra_selection)
            .filter(|id| {
                doc.get(**id)
                    .is_some_and(|o| o.class == seized_core::function::CLASS)
            })
            .flat_map(|f| seized_core::function::device_of(doc, *f, &c))
            .collect();
        seized_core::unplaced::of_functions(doc, &devices)
    }

    /// Updates connections (CON-036): the scope of [`Self::update_scope`], or with
    /// `regenerate` (Shift) every connection of the project, adopting changed project
    /// settings. One undoable step; returns the number of changes.
    pub(crate) fn update_connections(&mut self, regenerate: bool) -> Result<usize, String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        // PRJ-076: in a working section the update covers the section's pages, and never the
        // whole project.
        let scope = match (&self.section_cache, regenerate) {
            (None, true) => None,
            (None, false) => Some(self.update_scope()),
            (Some(section), true) => Some(section.clone()),
            (Some(section), false) => {
                Some(self.update_scope().intersection(section).copied().collect())
            }
        };
        // CON-050: potentials are assigned only by an update of the whole project.
        let project_wide = self.section_cache.is_none()
            && (regenerate || self.settings.bool(connection::UPDATE_PROJECT_SETTING));
        let unplaced = self.unplaced_in_scope(regenerate);
        let p = self.project.as_mut().ok_or("no project is open")?;
        let s = &mut p.session;
        let sync_pages: BTreeSet<ObjectId> = match &scope {
            Some(pages) => pages.clone(),
            None => s
                .doc
                .of_class(seized_core::props::class::PAGE)
                .map(|o| o.id)
                .collect(),
        };
        let options = s.connections.clone();
        let changes = with_cables(s, &sync_pages, |doc| {
            let mut changes = match scope {
                None => connection::regenerate(doc, &options),
                Some(pages) => connection::update_pages(doc, &pages, &options),
            };
            // CON-036: the unplaced connections in scope are oriented again.
            changes.extend(seized_core::unplaced::update(doc, &unplaced, &options));
            changes
        });
        let n = changes.len();
        let label = self.i18n.tr("Update connections").to_string();
        // With nothing else to change, the potentials alone (a step without changes is none).
        if changes.is_empty() {
            let potentials = if project_wide {
                seized_core::potential::update(&s.doc, &options)
            } else {
                Vec::new()
            };
            let n = potentials.len();
            s.commit_system(&label, potentials)
                .map_err(|e| e.to_string())?;
            return Ok(n);
        }
        s.commit_edit_then(
            &label,
            seized_core::command::Edit {
                user: Vec::new(),
                system: changes,
            },
            |doc| {
                if project_wide {
                    seized_core::potential::update(doc, &options)
                } else {
                    Vec::new()
                }
            },
        )
        .map_err(|e| e.to_string())?;
        Ok(n)
    }

    /// With automatic updates on, a page whose connections are out of date is updated when
    /// it becomes the open page (CON-036). Pages reached through interruption points follow
    /// with them (T4.6).
    pub(crate) fn update_on_page_switch(&mut self) {
        if self.connections_page == self.selected_page {
            return;
        }
        self.connections_page = self.selected_page;
        let Some(page) = self.selected_page else {
            return;
        };
        if !self.settings.bool(connection::AUTO_UPDATE_SETTING)
            || !self.can_edit()
            || !self.in_section(page)
        {
            return;
        }
        let Some(p) = self.project.as_mut() else {
            return;
        };
        let s = &mut p.session;
        if !connection::is_stale(&s.doc, page) {
            return;
        }
        let pages = BTreeSet::from([page]);
        let options = s.connections.clone();
        let changes = with_cables(s, &pages, |doc| {
            connection::update_pages(doc, &pages, &options)
        });
        let label = self.i18n.tr("Update connections").to_string();
        if let Err(e) = s.commit_system(&label, changes) {
            self.report_error(format!("Updating connections failed: {e}"));
        }
    }

    /// The connection points of the symbol the running command places, relative to its
    /// insertion point; none unless a symbol is being placed.
    fn placing_points(&self) -> Option<Vec<(Point, seized_core::symbol::Direction)>> {
        if let Some(points) = self
            .connection_symbol_points()
            .or_else(|| self.interruption_point_points())
            .or_else(|| self.bundle_point_points())
            .or_else(|| self.potential_point_points())
        {
            return Some(points);
        }
        let Tool::PlaceSymbol {
            library,
            number,
            variant,
            ..
        } = &self.tools.active
        else {
            return None;
        };
        let doc = &self.session()?.doc;
        let symbol = seized_core::component::symbol(doc, library, *number)?;
        let v = symbol.variants.get(variant)?;
        Some(v.points.iter().map(|p| (p.at, p.direction)).collect())
    }

    /// The symbol being placed as new components (not unplaced functions): library, number
    /// and variant; what multi-connect places (DEV-022).
    fn multi_connect_symbol(&self) -> Option<(String, u32, seized_core::symbol::VariantName)> {
        match &self.tools.active {
            Tool::PlaceSymbol {
                library,
                number,
                variant,
                existing,
                ..
            } if existing.is_empty() => Some((library.clone(), *number, *variant)),
            _ => None,
        }
    }

    /// Whether a press-drag would multi-connect: a symbol is being placed.
    pub(crate) fn can_multi_connect(&self) -> bool {
        self.multi_connect_symbol().is_some()
    }

    /// Where multi-connect from `from` to the column of `to` would place symbols (DEV-022).
    pub(crate) fn multi_connect_targets(
        &self,
        page: ObjectId,
        from: Point,
        to: Point,
    ) -> Vec<Point> {
        let (Some(points), Some(doc)) = (self.placing_points(), self.session().map(|s| &s.doc))
        else {
            return Vec::new();
        };
        connection::multi_connect(doc, page, &points, from.y, from.x, to.x)
    }

    /// The preview of a multi-connect drag: the symbol at every target with its lines.
    pub(crate) fn multi_connect_preview(
        &mut self,
        page: ObjectId,
        cursor: Point,
    ) -> Option<Vec<Shape>> {
        let from = self.multi_connect?;
        let targets = self.multi_connect_targets(page, from, cursor);
        let subject = self.tool_subject(page);
        let mut v: Vec<Shape> = targets
            .iter()
            .flat_map(|at| {
                subject
                    .iter()
                    .map(move |s| s.transform(&Transform::translate(*at)))
            })
            .collect();
        for at in &targets {
            v.extend(self.autoconnect_preview(page, *at, None));
        }
        Some(v)
    }

    /// Places the symbol at every multi-connect target as one step, without the properties
    /// dialog (DEV-022): the components take the proposed DTs.
    pub(crate) fn place_multi_connect(
        &mut self,
        page: ObjectId,
        from: Point,
        to: Point,
    ) -> Result<(), String> {
        let (library, number, variant) = self
            .multi_connect_symbol()
            .ok_or("no symbol is being placed")?;
        let targets = self.multi_connect_targets(page, from, to);
        if targets.is_empty() {
            return Ok(());
        }
        let c = self.completion();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let symbol = seized_core::component::symbol(doc, &library, number)
            .ok_or_else(|| format!("Symbol {number} of {library} is not in the project"))?;
        let (ids, changes) = seized_core::component::place_many(
            doc, page, &library, &symbol, variant, &targets, &c,
        )?;
        let label = self.i18n.tr("Insert symbol").to_string();
        self.commit_on_page(page, label, changes)?;
        self.remember_inserted(&library, number, variant);
        for id in ids {
            self.retain_variant(id, variant);
        }
        Ok(())
    }

    /// The autoconnect lines the running command would make on `page` (DEV-022): those of
    /// the symbol being placed at `cursor`, or of the selected components moved by `moving`.
    pub(crate) fn autoconnect_preview(
        &self,
        page: ObjectId,
        cursor: Point,
        moving: Option<Transform>,
    ) -> Vec<Shape> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        let lines = if let Some(points) = self.placing_points() {
            let added: Vec<_> = points
                .into_iter()
                .map(|(at, d)| (Point::new(at.x + cursor.x, at.y + cursor.y), d))
                .collect();
            connection::preview_lines(doc, page, &[], &Transform::translate(cursor), &added)
        } else if let Some(t) = moving.or_else(|| self.tools.active.moving_selection(cursor)) {
            // Components and connection symbols carry their points along (ADR-0042).
            let moved: Vec<ObjectId> = self
                .selected_elements(page)
                .iter()
                .filter(|o| {
                    o.class == seized_core::function::CLASS
                        || o.class == seized_core::connection_symbol::CLASS
                })
                .map(|o| o.id)
                .collect();
            if moved.is_empty() {
                return Vec::new();
            }
            connection::preview_lines(doc, page, &moved, &t, &[])
        } else {
            return Vec::new();
        };
        lines
            .into_iter()
            .map(|(a, b)| Shape::Line { a, b })
            .collect()
    }

    /// Quick snap's target near `cursor` on `page` while Q is held (GED-019): placing a
    /// symbol, the insertion point that puts one of its connection points on a possible
    /// connection line; in any other command, the nearest component's insertion point.
    pub(crate) fn quick_snap_target(
        &self,
        page: ObjectId,
        cursor: Point,
        tol: f64,
    ) -> Option<(Point, SnapKind)> {
        let doc = &self.session()?.doc;
        let reach = QUICK_SNAP_REACH * tol;
        if let Some(points) = self.placing_points() {
            return connection::quick_snap(doc, page, &points, cursor, reach)
                .map(|p| (p, SnapKind::QuickSnap));
        }
        doc.children(page)
            .filter_map(seized_core::component::insertion_point_of_component)
            .map(|p| (p, p.distance(cursor)))
            .filter(|(_, d)| *d <= reach)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(p, _)| (p, SnapKind::InsertionPoint))
    }
}

/// An update's changes for `pages` with the definition points of their cable definition lines
/// and shields brought in step first (CAB-002): `update` runs on a copy that has them, so the
/// sync and the update are one step. Without cable changes it runs on the document itself.
fn with_cables(
    s: &seized_core::command::Session,
    pages: &BTreeSet<ObjectId>,
    update: impl FnOnce(&seized_core::object::Document) -> Vec<seized_core::command::Change>,
) -> Vec<seized_core::command::Change> {
    let mut changes = seized_core::cable::sync(&s.doc, pages, &s.connections.cable_points);
    if changes.is_empty() {
        return update(&s.doc);
    }
    // Not through a session: its commit updates the connections by itself, and the update
    // would then build on connections that exist in the copy alone.
    let mut doc = s.doc.clone();
    for c in &changes {
        seized_core::compress::apply_to(&mut doc, c);
    }
    changes.extend(update(&doc));
    changes
}

#[cfg(test)]
mod tests {
    use seized_core::object::ObjectId;
    use seized_geom::pt;

    use crate::actions::tests::{Checked, test_state};

    /// A fresh project with one schematic page holding coils at `ys` (x = 20).
    fn with_coils(ys: &[f64]) -> (Checked, tempfile::TempDir, ObjectId, Vec<ObjectId>) {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "A").unwrap();
        s.create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let page = s.selected_page.expect("the new page is shown");
        let ids = ys
            .iter()
            .map(|y| {
                s.place_symbol(
                    page,
                    pt(20.0, *y),
                    seized_core::symbol_starter::NAME,
                    1,
                    seized_core::symbol::VariantName::A,
                )
                .unwrap()
            })
            .collect();
        (s, tmp, page, ids)
    }

    #[test]
    fn placing_and_moving_preview_the_lines_they_would_make() {
        // DEV-022: the live preview while placing and moving.
        let (mut s, _tmp, page, ids) = with_coils(&[100.0]);
        s.start_tool(crate::tools::Tool::PlaceSymbol {
            library: seized_core::symbol_starter::NAME.into(),
            number: 1,
            variant: seized_core::symbol::VariantName::A,
            ctrl_travel: 0.0,
            first: None,
            existing: Vec::new(),
        });
        let lines = s.autoconnect_preview(page, pt(20.0, 60.0), None);
        assert_eq!(
            lines,
            vec![seized_geom::Shape::Line {
                a: pt(20.0, 92.0),
                b: pt(20.0, 60.0)
            }]
        );
        assert!(s.autoconnect_preview(page, pt(30.0, 60.0), None).is_empty());
        s.tools.active = Default::default();
        // Moving: a second coil off the column, dragged onto it.
        let k2 = s
            .place_symbol(
                page,
                pt(40.0, 60.0),
                seized_core::symbol_starter::NAME,
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        s.element_selection.page = Some(page);
        s.element_selection.ids.insert(k2);
        let t = seized_geom::Transform::translate(pt(-20.0, 0.0));
        assert_eq!(s.autoconnect_preview(page, pt(0.0, 0.0), Some(t)).len(), 1);
        // The Move command previews the same way from its base point.
        s.tools.active = crate::tools::Tool::Move {
            base: Some(pt(40.0, 60.0)),
        };
        assert_eq!(s.autoconnect_preview(page, pt(20.0, 60.0), None).len(), 1);
        assert_eq!(ids.len(), 1);
    }

    #[test]
    fn quick_snap_pulls_the_symbol_onto_the_wire() {
        // GED-019 acceptance.
        let (mut s, _tmp, page, _) = with_coils(&[100.0, 60.0]);
        s.start_tool(crate::tools::Tool::PlaceSymbol {
            library: seized_core::symbol_starter::NAME.into(),
            number: 4,
            variant: seized_core::symbol::VariantName::A,
            ctrl_travel: 0.0,
            first: None,
            existing: Vec::new(),
        });
        assert_eq!(
            s.quick_snap_target(page, pt(21.0, 80.0), 0.5),
            Some((pt(20.0, 80.0), crate::snap::SnapKind::QuickSnap))
        );
        // Another command: insertion points are strong targets.
        s.tools.active = crate::tools::Tool::Move { base: None };
        assert_eq!(
            s.quick_snap_target(page, pt(21.0, 99.0), 0.5),
            Some((pt(20.0, 100.0), crate::snap::SnapKind::InsertionPoint))
        );
    }

    #[test]
    fn markers_show_until_connections_are_updated() {
        // UI-012 acceptance: a stale connection shows "#" and "*"; updating clears them.
        // CON-036: with automatic updates off, edits leave connections out of date.
        let (mut s, _tmp, page, _) = with_coils(&[100.0]);
        assert_eq!(s.connection_markers(), "");
        s.set_setting(
            seized_core::connection::AUTO_UPDATE_SETTING,
            seized_core::value::Value::Bool(false),
        )
        .unwrap();
        s.place_symbol(
            page,
            pt(20.0, 60.0),
            seized_core::symbol_starter::NAME,
            1,
            seized_core::symbol::VariantName::A,
        )
        .unwrap();
        assert_eq!(s.connection_markers(), "#*");
        assert!(s.update_connections(false).unwrap() > 0);
        assert_eq!(s.connection_markers(), "");
        let doc = &s.session().unwrap().doc;
        assert_eq!(seized_core::connection::connections(doc).count(), 1);
        // One undo step: undone, the page is out of date again.
        s.undo(1).unwrap();
        assert_eq!(s.connection_markers(), "#*");
    }

    #[test]
    fn switching_to_a_stale_page_updates_it() {
        // CON-036: with automatic updates on, opening a page brings it up to date.
        let (mut s, _tmp, page, _) = with_coils(&[100.0]);
        s.set_setting(
            seized_core::connection::AUTO_UPDATE_SETTING,
            seized_core::value::Value::Bool(false),
        )
        .unwrap();
        s.place_symbol(
            page,
            pt(20.0, 60.0),
            seized_core::symbol_starter::NAME,
            1,
            seized_core::symbol::VariantName::A,
        )
        .unwrap();
        s.update_on_page_switch();
        assert_eq!(s.connection_markers(), "#*", "off: nothing happens");
        s.set_setting(
            seized_core::connection::AUTO_UPDATE_SETTING,
            seized_core::value::Value::Bool(true),
        )
        .unwrap();
        s.create_page("2", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.update_on_page_switch();
        assert_eq!(s.connection_markers(), "#", "another page is open");
        s.selected_page = Some(page);
        s.update_on_page_switch();
        assert_eq!(s.connection_markers(), "");
    }

    #[test]
    fn a_manual_update_covers_the_selection_when_the_option_is_off() {
        // CON-036: off, only the selected pages are updated; Shift regenerates everything.
        let (mut s, _tmp, first, _) = with_coils(&[100.0]);
        s.create_page("2", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let second = s.selected_page.unwrap();
        for (k, v) in [
            (seized_core::connection::AUTO_UPDATE_SETTING, false),
            (seized_core::connection::UPDATE_PROJECT_SETTING, false),
        ] {
            s.set_setting(k, seized_core::value::Value::Bool(v))
                .unwrap();
        }
        for page in [first, second] {
            for y in [60.0, 20.0] {
                s.place_symbol(
                    page,
                    pt(20.0, y),
                    seized_core::symbol_starter::NAME,
                    1,
                    seized_core::symbol::VariantName::A,
                )
                .unwrap();
            }
        }
        let stale = |s: &Checked| s.stale_connection_pages();
        assert_eq!(stale(&s).len(), 2);
        // Nothing selected in the navigator: the open page.
        s.update_connections(false).unwrap();
        assert_eq!(stale(&s), std::collections::BTreeSet::from([first]));
        s.update_connections(true).unwrap();
        assert!(stale(&s).is_empty());
    }
}
