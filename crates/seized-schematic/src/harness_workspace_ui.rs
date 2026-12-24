//! Harness 3D documents in the desktop (T10.6, ADR-0156; spec HPRJ-024 … HPRJ-026, HPRJ-034,
//! HPRJ-080): a workspace or workdesk shown in the 3D view with the navigation cube turning to
//! the nearest orientation, the document panel with its General info, tree view and object
//! properties, and selection by click, Ctrl+click and the Alt+click list.

use std::collections::BTreeSet;

use crate::harness_visibility_ui::Look;
use eframe::egui;
use seized_core::harness_doc::{self as hd, Category, Section};
use seized_core::harness_prefs as prefs;
use seized_core::harness_project as hpj;
use seized_core::object::ObjectId;
use seized_core::value::Value;
use seized_geom::view3d::{Vec3, v3};

use crate::harness_project_ui::now;
use crate::state::AppState;

/// The navigation panel's tabs (HPRJ-024).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Tree,
    GeneralInfo,
    Properties,
}

/// The open 3D document's panel.
#[derive(Debug, Default)]
pub struct Panel {
    pub document: Option<ObjectId>,
    pub tab: Tab,
    /// Collapsed categories of the tree view.
    pub collapsed: BTreeSet<Category>,
    /// The selection the tree last followed.
    tree_selection: Vec<ObjectId>,
    /// The row under the mouse, highlighted in the scene (HPRJ-026).
    pub hovered: Option<ObjectId>,
    /// The Alt+click list: the objects at the spot and where to show it (HPRJ-080).
    pub pick_list: Option<(Vec<ObjectId>, egui::Pos2)>,
    /// The 3D model file to export to or import from (HPRJ-041, HPRJ-042).
    /// The material editor for a placement's own material (HPRJ-075).
    pub styles: crate::style_ui::StylePanel,
    /// The document's Properties section (HPRJ-017).
    pub props: crate::harness_properties_ui::PropsDraft,
    /// The workdesk section (HPRJ-038).
    pub workdesk: crate::harness_workdesk_ui::WorkdeskDraft,
    /// The drawings and images section (HPRJ-047, HPRJ-048).
    pub backgrounds: crate::harness_background_ui::BackgroundDraft,
    /// The Manipulate section (HPRJ-060, HPRJ-071, HPRJ-078).
    pub manipulate: crate::harness_manipulate_ui::ManipulateDraft,
    /// The auxiliary objects and annotations section (HWS-020, HWS-021).
    pub auxiliary: crate::harness_auxiliary_ui::AuxDraft,
    /// The patterns and alignment section (HPRJ-061, HPRJ-070, HPRJ-072).
    pub patterns: crate::harness_pattern_ui::PatternDraft,
    /// Isolation, interactive visibility and the highlight colour (HPRJ-065, HPRJ-079).
    pub view: crate::harness_visibility_ui::ViewState,
    /// The tree filter, search and view switches (HPRJ-027, HPRJ-031, HPRJ-067, HPRJ-081).
    pub find: crate::harness_search_ui::SearchDraft,
    /// The cutting planes section (HPRJ-069).
    pub cutting: crate::harness_cutting_ui::CuttingDraft,
    /// The work instructions section (HPRJ-068).
    pub instructions: crate::harness_instructions_ui::InstructionsDraft,
    /// The parts placed in the document since it was opened (HPRJ-029).
    pub history: seized_core::harness_bookmarks::History,
    /// The measurement (HPRJ-087).
    pub measure: crate::harness_measure_ui::Measuring,
    pub message: Option<String>,
}

impl AppState {
    /// The box around what placement `o` draws (ADR-0161), for picking and snapping.
    pub(crate) fn harness_bounds(
        &self,
        doc: &seized_core::object::Document,
        o: &seized_core::object::Object,
    ) -> (seized_geom::view3d::Vec3, seized_geom::view3d::Vec3) {
        seized_core::harness_doc_exchange::bounds(doc, o, &|h| self.model_by_hash(h))
    }

    /// Opens 3D document `id` (a workspace or workdesk) in the 3D view (HPRJ-024). In a
    /// shared project it is locked for this user; open for another user it opens for viewing
    /// only, and editing it gives the conflict window (HPRJ-002).
    pub fn open_harness_document(&mut self, id: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let kind = doc
            .get(id)
            .filter(|o| o.class == hpj::DOCUMENT_CLASS)
            .and_then(hpj::kind)
            .ok_or("the document no longer exists")?;
        if !kind.is_3d() {
            return Err("Only workspaces and workdesks open in the 3D view".into());
        }
        self.lock_opened_page(id, "document");
        self.activate_view3d(None);
        self.view3d.open(id);
        self.view3d.nearest_cube = true;
        if !crate::dock::contains(&self.dock, crate::dock::Tab::View3d) {
            crate::dock::toggle_panel(&mut self.dock, &mut self.flyouts, crate::dock::Tab::View3d);
        }
        self.selection3d.clear();
        self.harness_panel = Some(Panel {
            document: Some(id),
            ..Panel::default()
        });
        Ok(())
    }

    /// The open harness 3D document, for a command that needs one.
    pub(crate) fn required_harness_document(&self) -> Result<ObjectId, String> {
        self.open_harness_document_id()
            .ok_or_else(|| "Open a workspace or workdesk first".into())
    }

    /// The open harness 3D document, if the 3D view shows one.
    pub fn open_harness_document_id(&self) -> Option<ObjectId> {
        let id = self.view3d.layout_space?;
        self.session()?
            .doc
            .get(id)
            .filter(|o| o.class == hpj::DOCUMENT_CLASS)
            .map(|o| o.id)
    }

    /// Brings the 3D view's scene up to date with the open harness document: its placements as
    /// boxes, selected, permanently highlighted or hovered ones in their colours, hidden ones
    /// left out (HPRJ-026).
    pub fn sync_harness_view(&mut self, document: ObjectId) {
        // HPRJ-047, HPRJ-048: the drawings and images first, under everything else.
        let (mut key, mut meshes): (Vec<_>, Vec<_>) =
            self.harness_background_meshes(document).into_iter().unzip();
        // HPRJ-065, HPRJ-079: hidden, ghosted, highlighted, selected or plain.
        let looks = self.harness_looks(document);
        let Some(s) = self.session() else { return };
        let painter = crate::style_ui::Painter::new(&s.doc);
        // HPRJ-069: the placements' meshes, those allowing it cut once all are known (the
        // sliders span the whole scene).
        let mut placed_meshes: Vec<(bool, seized_geom::view3d::Mesh)> = Vec::new();
        for o in s
            .doc
            .children(document)
            .filter(|o| o.class == hd::PLACEMENT_CLASS)
            .filter(|o| !seized_core::harness_options::filtered_out(&s.doc, document, o))
        {
            let look = looks.of(o);
            let Some(color) = look.color(looks.colors.item) else {
                continue;
            };
            let plain = look == Look::Normal;
            // ADR-0160, ADR-0161: the part's window or the imported model, else a box.
            let drawn =
                seized_core::harness_doc_exchange::placement_bodies(&s.doc, o, color, &|h| {
                    self.model_by_hash(h)
                });
            // HPRJ-075: a placement in no other colour shows its own or assigned material,
            // else each body's from the part's 3D window or the imported model.
            for b in drawn {
                let mut m = b.mesh;
                if plain
                    && !painter.paint(&mut m, o, &b.frame)
                    && let Some(look) = s.doc.get(b.look)
                {
                    painter.paint(&mut m, look, &b.frame);
                }
                placed_meshes.push((seized_core::harness_doc_exchange::allow_cutting(o), m));
            }
        }
        let cutting = s
            .doc
            .get(document)
            .filter(|d| seized_core::harness_cutting::is_on(d))
            .map(|d| {
                seized_core::harness_cutting::planes(d, seized_core::harness_cutting::PLANES_KEY)
            });
        let bounds = placed_meshes
            .iter()
            .flat_map(|(_, m)| m.positions.iter().copied())
            .fold(None, |b: Option<(Vec3, Vec3)>, p| {
                Some(b.map_or((p, p), |(lo, hi)| {
                    (
                        v3(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z)),
                        v3(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z)),
                    )
                }))
            });
        for (allow, m) in placed_meshes {
            let m = match (&cutting, bounds) {
                (Some(planes), Some((lo, hi))) if allow => {
                    seized_core::harness_cutting::cut(&m, planes, lo, hi)
                }
                _ => m,
            };
            key.push(crate::viewport3d::mesh_key("harness", &m));
            meshes.push(m);
        }
        // HWS-020, HWS-021: auxiliary objects and annotations, unless switched off (HPRJ-081).
        let (hide_points, hide_aux) = self.harness_panel.as_ref().map_or((false, false), |p| {
            (p.find.hide_control_points, p.find.hide_auxiliary)
        });
        if !hide_aux {
            for m in self.harness_auxiliary_meshes(document) {
                key.push(crate::viewport3d::mesh_key("harness_auxiliary", &m));
                meshes.push(m);
            }
        }
        // HPRJ-081: every path's ends marked, and its control points unless switched off.
        for m in crate::harness_draw_ui::point_meshes(&s.doc, document, &looks, hide_points) {
            key.push(crate::viewport3d::mesh_key("harness_point", &m));
            meshes.push(m);
        }
        // HPRJ-077, HPRJ-082: shared points and loops.
        for m in crate::harness_organizers_ui::meshes(&s.doc, document) {
            key.push(crate::viewport3d::mesh_key("harness_organizers", &m));
            meshes.push(m);
        }
        // HWS-026: the junctions of cable trays.
        for m in crate::harness_trays_ui::junction_meshes(&s.doc, document) {
            key.push(crate::viewport3d::mesh_key("harness_junctions", &m));
            meshes.push(m);
        }
        // HWS-028: the surface protections over their bundles.
        for m in crate::harness_protection_ui::meshes(&s.doc, document, &painter) {
            key.push(crate::viewport3d::mesh_key("harness_protections", &m));
            meshes.push(m);
        }
        // HPRJ-087: the measurement.
        if let Some(p) = &self.harness_panel {
            for m in crate::harness_measure_ui::meshes(&p.measure) {
                key.push(crate::viewport3d::mesh_key("harness_measure", &m));
                meshes.push(m);
            }
        }
        // HWS-051: the imported panel layout.
        for m in
            crate::harness_panel_layout_ui::meshes(&s.doc, document, &|h| self.model_by_hash(h))
        {
            key.push(crate::viewport3d::mesh_key("harness_panel_layout", &m));
            meshes.push(m);
        }
        // T10.8: the paths as tubes of their diameters.
        for (id, mut m) in crate::harness_draw_ui::path_meshes(&s.doc, document, &looks) {
            // HPRJ-075: a bundle, cable or wire in its material.
            if let Some(o) = s.doc.get(id)
                && looks.of(o) == crate::harness_visibility_ui::Look::Normal
            {
                painter.paint(&mut m, o, &Default::default());
            }
            key.push(crate::viewport3d::mesh_key("harness_path", &m));
            meshes.push(m);
        }
        if !self.view3d.shows(&key) {
            self.view3d.set_items(key, meshes, Vec::new());
        }
    }

    /// Takes the 3D view's last click for the open harness document (HPRJ-080): a click selects
    /// the nearest selectable object, Ctrl+click adds or removes it, Alt+click lists every
    /// selectable object at the spot.
    pub fn take_harness_click(&mut self) {
        let Some(document) = self.open_harness_document_id() else {
            return;
        };
        let Some(c) = self.view3d.clicked.take() else {
            return;
        };
        // HPRJ-065: what is not drawn is not picked.
        let looks = self.harness_looks(document);
        let Some(s) = self.session() else { return };
        let boxes: Vec<(ObjectId, _, _)> = s
            .doc
            .children(document)
            .filter(|o| o.class == hd::PLACEMENT_CLASS && hd::selectable(o))
            .filter(|o| looks.of(o).pickable())
            .map(|o| {
                let (lo, hi) = self.harness_bounds(&s.doc, o);
                (o.id, lo, hi)
            })
            .collect();
        let hits = seized_geom::view3d::pick_all(c.origin, c.dir, &boxes);
        if c.alt {
            if let Some(p) = &mut self.harness_panel {
                p.pick_list = Some((hits, c.screen));
            }
            return;
        }
        // HPRJ-065: in interactive visibility a click on a hidden object shows it for good.
        if looks.interactive
            && let Some(id) = hits.first().copied()
            && s.doc.get(id).is_some_and(hd::hidden)
        {
            if let Err(e) = self.reveal_harness_object(id) {
                self.report_error(e);
            }
            return;
        }
        match (hits.first(), c.ctrl) {
            (Some(id), true) => {
                if let Some(k) = self.selection3d.iter().position(|x| x == id) {
                    self.selection3d.remove(k);
                } else {
                    self.selection3d.push(*id);
                }
            }
            (Some(id), false) => self.selection3d = vec![*id],
            (None, false) => self.selection3d.clear(),
            (None, true) => {}
        }
    }

    /// Toggles state `key` (hidden, unselectable, highlighted) of object `id` (HPRJ-026).
    pub fn toggle_harness_state(&mut self, id: ObjectId, key: &str) -> Result<(), String> {
        let c = hd::toggle(&self.session().ok_or("No project")?.doc, id, key)
            .ok_or("No such object")?;
        self.harness_project_commit("Change state", vec![c])?;
        // A hidden or unselectable object leaves the selection.
        if key != hd::HIGHLIGHTED_KEY {
            self.selection3d.retain(|x| *x != id);
        }
        Ok(())
    }

    /// Sets a 3D document's General info `key` (creator, revision, description; HPRJ-025).
    pub fn set_harness_document_info(
        &mut self,
        document: ObjectId,
        key: &str,
        text: &str,
    ) -> Result<(), String> {
        self.harness_project_commit("General info", hd::set_info(document, key, text, now()))
    }

    /// Sets object `id`'s `key` from text, typed as the property's type.
    pub fn set_harness_object_text(
        &mut self,
        id: ObjectId,
        key: &str,
        text: &str,
    ) -> Result<(), String> {
        let s = self.session().ok_or("No project")?;
        let o = s.doc.get(id).ok_or("No such object")?;
        let def = seized_core::props::PropertyRegistry::shared()
            .get(&o.class, key)
            .ok_or_else(|| format!("{key} is not a property of {}", o.class))?;
        let value = seized_core::props::parse_typed(def, text, o.get(key), &self.display_format())
            .map_err(|e| format!("{}: {e}", def.name))?;
        // HPRJ-038: a control point moved in X or Y goes through the workdesk's grid.
        if o.class == seized_core::harness_paths::CONTROL_POINT_CLASS
            && crate::harness_workdesk_ui::snaps(key)
            && let Some(v) = &value
        {
            let to = crate::harness_workdesk_ui::moved(o, key, v);
            return self.move_harness_control_point(id, to);
        }
        self.harness_project_commit(
            &def.name.clone(),
            vec![seized_core::command::Change::SetProp {
                id,
                key: key.to_string(),
                slot: 0,
                value,
            }],
        )
    }
}

/// The document panel (HPRJ-024 … HPRJ-026, HPRJ-034) and the Alt+click list (HPRJ-080).
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    // An armed part navigator takes the click for placing (HPRJ-062).
    if !state.take_harness_reconnect_click()
        && !state.take_harness_measure_click()
        && !state.take_harness_place_click()
        && !state.take_hub_place_click()
        && !state.take_harness_draw_click()
        && !state.take_harness_route_click()
    {
        state.take_harness_click();
    }
    let Some(mut p) = state.harness_panel.take() else {
        return;
    };
    let Some(document) = p
        .document
        .filter(|d| Some(*d) == state.open_harness_document_id())
    else {
        // The 3D view shows something else now.
        return;
    };
    let i = state.i18n.clone();
    let mut asks: Vec<crate::harness_library_ui::Ask> = Vec::new();
    let mut open = true;
    let texture = state.harness_node_preview_texture(ctx, document);
    // HPRJ-066: F2 to F9 over the 3D view use the document's first eight views.
    if let Some(n) = crate::harness_search_ui::view_key(ctx, state.view3d.hovered) {
        asks.push(Box::new(move |s: &mut AppState| s.use_layout_view(n)));
    }
    let name = state
        .session()
        .and_then(|s| s.doc.get(document))
        .map(|o| o.text(hpj::NAME_KEY).to_string())
        .unwrap_or_default();
    // HLIB-073: the plug-ins that target the workspace, run after the panel.
    let plugin_items = state.plugin_menu("workspace");
    let mut plugin_run: Option<crate::plugins::MenuItem> = None;
    egui::Window::new(format!("{} – {name}", i.tr("Document")))
        .id(egui::Id::unique("harness_document_panel"))
        .open(&mut open)
        .default_width(340.0)
        .show(ctx, |ui| {
            let Some(s) = state.session() else { return };
            let doc = &s.doc;
            ui.horizontal(|ui| {
                for (t, label) in [
                    (Tab::Tree, "Tree view"),
                    (Tab::GeneralInfo, "General info"),
                    (Tab::Properties, "Properties"),
                ] {
                    ui.selectable_value(&mut p.tab, t, i.tr(label));
                }
                plugin_run = crate::plugins::items_menu(ui, &i, &plugin_items);
            });
            crate::harness_exchange_ui::document_exchange(state, ui, &i, document, &mut asks);
            crate::harness_options_ui::document_panel(state, ui, &i, document, &mut asks);
            crate::harness_cutting_ui::section(state, ui, &i, document, &mut p.cutting, &mut asks);
            crate::harness_manipulate_ui::section(
                state,
                ui,
                &i,
                document,
                &mut p.manipulate,
                &mut asks,
            );
            crate::harness_auxiliary_ui::section(
                state,
                ui,
                &i,
                document,
                &mut p.auxiliary,
                &mut asks,
            );
            crate::harness_pattern_ui::section(state, ui, &i, document, &mut p.patterns, &mut asks);
            crate::harness_visibility_ui::section(state, ui, &i, &mut p.view, &mut asks);
            crate::harness_search_ui::section(state, ui, &i, &mut p.find, &mut asks);
            crate::saved_views_ui::section(state, ui, &i, document, &mut asks);
            crate::harness_instructions_ui::section(
                state,
                ui,
                &i,
                document,
                &mut p.instructions,
                &mut asks,
            );
            crate::harness_measure_ui::section(ui, &i, &mut p.measure);
            crate::harness_connections_ui::section(state, ui, &i, &mut asks);
            crate::harness_organizers_ui::section(state, ui, &i, &mut asks);
            crate::harness_accessories_ui::section(state, ui, &i, &mut asks);
            crate::harness_attached_ui::section(state, ui, &i, &mut asks);
            crate::harness_protection_ui::section(state, ui, &i, &mut p.styles, &mut asks);
            crate::harness_trays_ui::section(state, ui, &i, &mut asks);
            crate::harness_cable_units_ui::section(state, ui, &i, &mut asks);
            crate::harness_boxes_ui::section(state, ui, &i, &mut asks);
            crate::harness_complex_ui::section(state, ui, &i, &mut asks);
            crate::harness_terminal_strips_ui::section(state, ui, &i, &mut asks);
            crate::harness_panel_layout_ui::section(state, ui, &i, &mut asks);
            crate::harness_replace_ui::section(state, ui, &i, &mut asks);
            crate::harness_prototypes_ui::section(state, ui, &i, &mut asks);
            crate::harness_tasks_ui::section(state, ui, &i, &mut asks);
            crate::harness_doc_import_ui::section(state, ui, &i, &mut asks);
            // HWS-008: a special component on a path comes off it.
            if let Some(id) = state.selection3d.first().copied().filter(|id| {
                doc.get(*id)
                    .and_then(seized_core::harness_path_parts::on_point)
                    .is_some()
            }) && ui.button(i.tr("Remove from path")).clicked()
            {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.remove_harness_special(id)
                }));
            }
            // HWS-011: the document's bill of materials.
            egui::CollapsingHeader::new(i.tr("Bill of materials"))
                .id_salt(("harness_bom_lines", document))
                .show(ui, |ui| {
                    egui::Grid::new(("harness_bom_grid", document))
                        .striped(true)
                        .show(ui, |ui| {
                            for h in ["Part number", "Variant", "Quantity", "Length (mm)"] {
                                ui.strong(i.tr(h));
                            }
                            ui.end_row();
                            for l in
                                seized_core::harness_path_parts::bill_of_materials(doc, document)
                            {
                                ui.label(&l.number);
                                ui.label(&l.variant);
                                ui.label(l.quantity.to_string());
                                ui.label(l.length.map(|v| format!("{v:.1}")).unwrap_or_default());
                                ui.end_row();
                            }
                        });
                });
            // HWS-004: the selection deleted, a prefabricated cable as a whole.
            if !state.selection3d.is_empty() && ui.button(i.tr("Delete selected")).clicked() {
                asks.push(Box::new(|s: &mut AppState| s.delete_harness_selection()));
            }
            // HPRJ-079: the tooltip of the object under the mouse.
            if let Some(t) = crate::harness_visibility_ui::tooltip(state) {
                ui.label(t);
            }
            // HPRJ-075: the selected placement's or path's styles, edited as its own copies.
            if let Some(o) = state
                .selection3d
                .first()
                .and_then(|id| doc.get(*id))
                .filter(|o| [hd::PLACEMENT_CLASS, hd::PATH_CLASS].contains(&o.class.as_str()))
            {
                use seized_core::harness_style as st;
                // HLIB-039: a path is hatched in the drawings made from the document.
                let path = o.class == hd::PATH_CLASS;
                for class in [st::MATERIAL_CLASS, st::HATCH_CLASS] {
                    if path || class == st::MATERIAL_CLASS {
                        let edit = Some(&mut p.styles);
                        let home = crate::style_ui::Home::Project;
                        crate::style_ui::style_row(ui, &i, state, home, o, class, edit, &mut asks);
                    }
                }
            }
            crate::style_ui::editor(
                ui,
                &i,
                crate::style_ui::Home::Project,
                &mut p.styles,
                &mut asks,
            );
            ui.separator();
            match p.tab {
                Tab::GeneralInfo => {
                    let Some(o) = doc.get(document) else { return };
                    let fmt = state.display_format();
                    egui::Grid::new("harness_doc_info").show(ui, |ui| {
                        ui.label(i.tr("Name"));
                        ui.label(o.text(hpj::NAME_KEY));
                        ui.end_row();
                        for (label, key) in [
                            ("Created", hpj::CREATED_KEY),
                            ("Last change", hpj::MODIFIED_KEY),
                        ] {
                            ui.label(i.tr(label));
                            ui.label(o.get(key).map(|v| v.display(&fmt)).unwrap_or_default());
                            ui.end_row();
                        }
                        for (label, key) in [
                            ("Creator", hpj::CREATOR_KEY),
                            ("Revision", hd::REVISION_KEY),
                            ("Description", hpj::DESCRIPTION_KEY),
                        ] {
                            ui.label(i.tr(label));
                            let mut text = o.text(key).to_string();
                            if crate::widgets::kept(ui, (document, key), &mut text, |ui, t| {
                                ui.text_edit_singleline(t)
                            }) {
                                asks.push(Box::new(move |s: &mut AppState| {
                                    s.set_harness_document_info(document, key, &text)
                                }));
                            }
                            ui.end_row();
                        }
                    });
                    ui.separator();
                    crate::harness_properties_ui::section(
                        state,
                        ui,
                        &i,
                        document,
                        texture,
                        true,
                        &mut p.props,
                        &mut asks,
                    );
                    ui.separator();
                    crate::harness_workdesk_ui::section(
                        state,
                        ui,
                        &i,
                        document,
                        &mut p.workdesk,
                        &mut asks,
                    );
                    crate::harness_background_ui::section(
                        state,
                        ui,
                        &i,
                        document,
                        &mut p.backgrounds,
                        &mut asks,
                    );
                }
                Tab::Tree => {
                    // HPRJ-026: + expands, - collapses, * expands all, / collapses all.
                    // HPRJ-027: the tree view filter.
                    let groups = seized_core::harness_search::filter_tree(
                        doc,
                        hd::tree(doc, document),
                        &p.find.filter,
                    );
                    let names = doc.get(document).map(|d| {
                        seized_core::harness_project_prefs::TreeNames::new(
                            doc,
                            d,
                            &state.settings,
                            state.display_format(),
                        )
                    });
                    let (plus, minus, star, slash) = ui.input(|k| {
                        (
                            k.key_pressed(egui::Key::Plus),
                            k.key_pressed(egui::Key::Minus),
                            k.events
                                .iter()
                                .any(|e| matches!(e, egui::Event::Text(t) if t == "*")),
                            k.key_pressed(egui::Key::Slash),
                        )
                    });
                    let selected_cat = state
                        .selection3d
                        .first()
                        .and_then(|id| doc.get(*id))
                        .map(hd::category);
                    if let Some(c) = selected_cat {
                        if plus {
                            p.collapsed.remove(&c);
                        }
                        if minus {
                            p.collapsed.insert(c);
                        }
                    }
                    // HDOC-061: what is selected in the view shows in the tree, unless the user
                    // wants the tree left alone.
                    if p.tree_selection != state.selection3d {
                        p.tree_selection.clone_from(&state.selection3d);
                        if let Some(c) = selected_cat
                            && !state.settings.bool(prefs::KEEP_TREE_SETTING)
                        {
                            p.collapsed.remove(&c);
                        }
                    }
                    if star {
                        p.collapsed.clear();
                    }
                    if slash {
                        p.collapsed.extend(groups.iter().map(|g| g.category));
                    }
                    p.hovered = None;
                    egui::ScrollArea::vertical()
                        .max_height(360.0)
                        .show(ui, |ui| {
                            for g in &groups {
                                let collapsed = p.collapsed.contains(&g.category);
                                let head = format!(
                                    "{} {} ({})",
                                    if collapsed { "+" } else { "-" },
                                    i.tr(g.category.label()),
                                    g.rows.len()
                                );
                                if ui.selectable_label(false, head).clicked() {
                                    if collapsed {
                                        p.collapsed.remove(&g.category);
                                    } else {
                                        p.collapsed.insert(g.category);
                                    }
                                }
                                if collapsed {
                                    continue;
                                }
                                for id in &g.rows {
                                    let Some(o) = doc.get(*id) else { continue };
                                    let id = *id;
                                    // HWS-031: a box's members under it.
                                    let depth =
                                        seized_core::harness_boxes::chain(doc, o).len() as f32;
                                    let row = ui.horizontal(|ui| {
                                        ui.add_space(14.0 + 14.0 * depth);
                                        let hovered = ui.rect_contains_pointer(ui.max_rect());
                                        let st = hd::row_state(o, hovered);
                                        let mut text = egui::RichText::new(
                                            names.as_ref().map_or(String::new(), |n| n.of(o)),
                                        );
                                        if st.greyed {
                                            text = text.color(ui.visuals().weak_text_color());
                                        }
                                        let sel = state.selection3d.contains(&id);
                                        if ui.selectable_label(sel, text).clicked()
                                            && hd::selectable(o)
                                        {
                                            let ctrl = ui.input(|k| k.modifiers.command);
                                            asks.push(Box::new(move |s: &mut AppState| {
                                                if ctrl {
                                                    if !s.selection3d.contains(&id) {
                                                        s.selection3d.push(id);
                                                    }
                                                } else {
                                                    s.selection3d = vec![id];
                                                }
                                                Ok(())
                                            }));
                                        }
                                        for (shown, key, on, off) in [
                                            (
                                                st.show_hide_icon,
                                                hd::HIDDEN_KEY,
                                                i.tr("Show"),
                                                i.tr("Hide"),
                                            ),
                                            (
                                                st.selectable_icon,
                                                hd::UNSELECTABLE_KEY,
                                                i.tr("Selectable"),
                                                i.tr("Not selectable"),
                                            ),
                                            (
                                                st.highlight_icon,
                                                hd::HIGHLIGHTED_KEY,
                                                i.tr("Remove highlight"),
                                                i.tr("Highlight"),
                                            ),
                                        ] {
                                            if !shown {
                                                continue;
                                            }
                                            let active =
                                                o.get(key).and_then(Value::as_bool) == Some(true);
                                            if ui
                                                .small_button(if active { on } else { off })
                                                .clicked()
                                            {
                                                asks.push(Box::new(move |s: &mut AppState| {
                                                    s.toggle_harness_state(id, key)
                                                }));
                                            }
                                        }
                                        hovered
                                    });
                                    if row.inner {
                                        p.hovered = Some(id);
                                    }
                                    // HPRJ-094: a wire's lengths in its tooltip.
                                    if o.class == hd::PATH_CLASS
                                        && o.text(hd::PATH_KIND_KEY) == "wire"
                                    {
                                        row.response.on_hover_text(format!(
                                            "{}: {:.1} mm\n{}: {:.1} mm",
                                            i.tr("Length"),
                                            seized_core::harness_routing::length(doc, o),
                                            i.tr("Raw length"),
                                            seized_core::harness_routing::raw_length(doc, o),
                                        ));
                                    }
                                }
                            }
                        });
                }
                Tab::Properties => {
                    let Some(id) = state.selection3d.first().copied() else {
                        ui.label(i.tr("Select an object."));
                        return;
                    };
                    let Some(o) = doc.get(id) else { return };
                    for sec in hd::sections(o) {
                        let label = match sec {
                            Section::General => "General",
                            Section::Advanced => "Advanced",
                            Section::Position => "Position",
                            Section::Constraints => "Constraints",
                            Section::Routing => "Routing",
                            Section::AttachedDocuments => "Attached documents",
                            Section::FreeProperties => "Free properties",
                            Section::PartProperties => "Part properties",
                            Section::Path => "Path",
                            Section::Harness => "Wire harness",
                        };
                        egui::CollapsingHeader::new(i.tr(label))
                            .default_open(matches!(
                                sec,
                                Section::General
                                    | Section::Position
                                    | Section::Path
                                    | Section::Harness
                            ))
                            .show(ui, |ui| match sec {
                                Section::General => {
                                    egui::Grid::new("harness_obj_general").show(ui, |ui| {
                                        ui.label(i.tr("Name"));
                                        let mut text = o.text(hd::NAME_KEY).to_string();
                                        if crate::widgets::kept(ui, id, &mut text, |ui, t| {
                                            ui.text_edit_singleline(t)
                                        }) {
                                            asks.push(Box::new(move |s: &mut AppState| {
                                                s.set_harness_object_text(id, hd::NAME_KEY, &text)
                                            }));
                                        }
                                        ui.end_row();
                                        if o.class == hd::PLACEMENT_CLASS
                                            || o.class == hd::PATH_CLASS
                                        {
                                            crate::harness_group_ui::harness_row(
                                                ui, &i, doc, o, &mut asks,
                                            );
                                        }
                                        if o.class == hd::PLACEMENT_CLASS {
                                            ui.label(i.tr("Part number"));
                                            ui.label(o.text(hd::PART_KEY));
                                            ui.end_row();
                                            ui.label(i.tr("Part variant"));
                                            ui.label(o.text(hd::VARIANT_KEY));
                                            ui.end_row();
                                        }
                                        for (label, key, value) in [
                                            ("Selectable", hd::UNSELECTABLE_KEY, hd::selectable(o)),
                                            (
                                                "Highlighted permanently",
                                                hd::HIGHLIGHTED_KEY,
                                                hd::highlighted(o),
                                            ),
                                        ] {
                                            let mut v = value;
                                            if ui.checkbox(&mut v, i.tr(label)).changed() {
                                                asks.push(Box::new(move |s: &mut AppState| {
                                                    s.toggle_harness_state(id, key)
                                                }));
                                            }
                                            ui.end_row();
                                        }
                                    });
                                }
                                Section::Position => {
                                    egui::Grid::new("harness_obj_position").show(ui, |ui| {
                                        for (label, key) in [
                                            ("X", hd::TRANSFORM_KEYS[0]),
                                            ("Y", hd::TRANSFORM_KEYS[1]),
                                            ("Z", hd::TRANSFORM_KEYS[2]),
                                        ] {
                                            ui.label(label);
                                            let mut v =
                                                o.get(key).and_then(Value::as_dec).unwrap_or(0.0);
                                            if ui
                                                .add(egui::DragValue::new(&mut v).suffix(" mm"))
                                                .changed()
                                            {
                                                let t = v.to_string();
                                                asks.push(Box::new(move |s: &mut AppState| {
                                                    s.set_harness_object_text(id, key, &t)
                                                }));
                                            }
                                            ui.end_row();
                                        }
                                    });
                                }
                                Section::Advanced => {
                                    crate::harness_group_ui::advanced_section(ui, &i, o, &mut asks);
                                }
                                Section::Harness => {
                                    crate::harness_group_ui::harness_section(
                                        ui, &i, doc, o, &mut asks,
                                    );
                                }
                                Section::Path => {
                                    crate::harness_draw_ui::path_section(ui, &i, doc, o, &mut asks);
                                }
                                _ => {
                                    ui.label(i.tr("Filled by later tasks of phase 10."));
                                }
                            });
                    }
                }
            }
            if let Some(m) = &p.message {
                ui.colored_label(ui.visuals().error_fg_color, m);
            }
        });
    // HPRJ-080: the Alt+click list; picking an entry selects it.
    if let Some((list, at)) = p.pick_list.clone() {
        let mut keep = true;
        egui::Area::new(egui::Id::unique("harness_pick_list"))
            .fixed_pos(at)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    if list.is_empty() {
                        ui.label(i.tr("Nothing selectable here"));
                    }
                    for id in &list {
                        let name = state
                            .session()
                            .and_then(|s| s.doc.get(*id))
                            .map(|o| o.text(hd::NAME_KEY).to_string())
                            .unwrap_or_default();
                        if ui.button(name).clicked() {
                            let id = *id;
                            asks.push(Box::new(move |s: &mut AppState| {
                                s.selection3d = vec![id];
                                Ok(())
                            }));
                            keep = false;
                        }
                    }
                    if ui.button(i.tr("Close")).clicked() {
                        keep = false;
                    }
                });
            });
        if !keep {
            p.pick_list = None;
        }
    }
    let mut message = None;
    for a in asks {
        if let Err(e) = a(state) {
            message = Some(e);
        }
    }
    if let Some(item) = plugin_run {
        state.run_extension(&item.action);
    }
    p.message = message;
    if open {
        state.harness_panel = Some(p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_library::ItemType;
    use seized_geom::view3d::v3;

    fn setup() -> (
        tempfile::TempDir,
        crate::actions::tests::Checked,
        ObjectId,
        Vec<ObjectId>,
    ) {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_project(
            tmp.path(),
            "P",
            &["V".to_string()],
            None,
            hpj::Flavour::Harness,
        )
        .unwrap();
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        // Two connectors behind each other along Z, one beside.
        let mut ids = Vec::new();
        let mut changes = Vec::new();
        for (name, at) in [
            ("X1", [0.0, 0.0, 0.0]),
            ("X2", [0.0, 0.0, 50.0]),
            ("X3", [100.0, 0.0, 0.0]),
        ] {
            let (id, c) = hd::new_placement(ws, "C-1", "", ItemType::Connector, name, at);
            ids.push(id);
            changes.push(c);
        }
        s.harness_project_commit("place", changes).unwrap();
        s.open_harness_document(ws).unwrap();
        (tmp, s, ws, ids)
    }

    fn click(s: &mut AppState, alt: bool, ctrl: bool, x: f64) {
        s.view3d.clicked = Some(crate::viewport3d::Click {
            origin: v3(x, 0.0, 500.0),
            dir: v3(0.0, 0.0, -1.0),
            ctrl,
            alt,
            shift: false,
            screen: egui::pos2(0.0, 0.0),
        });
        s.take_harness_click();
    }

    #[test]
    fn clicks_select_and_alt_lists_the_hidden_one() {
        let (_tmp, mut s, ws, ids) = setup();
        assert_eq!(s.open_harness_document_id(), Some(ws));
        assert!(s.view3d.nearest_cube);
        // A click selects the nearest; Ctrl adds another.
        click(&mut s, false, false, 0.0);
        assert_eq!(s.selection3d, vec![ids[1]]);
        click(&mut s, false, true, 100.0);
        assert_eq!(s.selection3d, vec![ids[1], ids[2]]);
        // HPRJ-080 AC: Alt+click lists both overlapping objects, the hidden one too.
        click(&mut s, true, false, 0.0);
        let list = s
            .harness_panel
            .as_ref()
            .unwrap()
            .pick_list
            .clone()
            .unwrap()
            .0;
        assert_eq!(list, vec![ids[1], ids[0]]);
        // An unselectable object is not picked.
        s.toggle_harness_state(ids[1], hd::UNSELECTABLE_KEY)
            .unwrap();
        click(&mut s, false, false, 0.0);
        assert_eq!(s.selection3d, vec![ids[0]]);
    }

    #[test]
    fn hiding_and_the_revision_text() {
        let (_tmp, mut s, ws, ids) = setup();
        // HPRJ-026 AC: hidden through the row icon: greyed, not drawn, icon kept.
        s.toggle_harness_state(ids[2], hd::HIDDEN_KEY).unwrap();
        let o = s.session().unwrap().doc.get(ids[2]).unwrap().clone();
        let st = hd::row_state(&o, false);
        assert!(st.greyed && st.show_hide_icon);
        s.sync_harness_view(ws);
        // HPRJ-025 AC: a revision text survives reopening.
        s.set_harness_document_info(ws, hd::REVISION_KEY, "B.2")
            .unwrap();
        let path = s.project.as_ref().unwrap().path.clone();
        s.close_project();
        s.open_project(&path, seized_store::project_file::OpenMode::Default)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.get(ws).unwrap().text(hd::REVISION_KEY), "B.2");
        // A position is edited through the properties.
        s.set_harness_object_text(ids[0], hd::TRANSFORM_KEYS[0], "12.5")
            .unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(hd::position(doc.get(ids[0]).unwrap())[0], 12.5);
    }
}
