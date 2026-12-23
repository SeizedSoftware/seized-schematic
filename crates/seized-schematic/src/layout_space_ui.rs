//! Layout spaces in the application (T8.2, ADR-0119; spec P3D-001, P3D-002): the layout
//! space navigator with New, Open, Properties and Delete.

use seized_core::action::ActionRegistry;
use seized_core::layout_space;
use seized_core::object::ObjectId;

use crate::state::AppState;

impl AppState {
    /// New layout space (P3D-001): named with the next free number (P3D-002), opened in the
    /// 3D view.
    pub fn new_layout_space(&mut self) -> Result<ObjectId, String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        let doc = &p.session.doc;
        let (id, change) = layout_space::create(doc, p.root, &layout_space::next_name(doc), "")?;
        let label = self.i18n.tr("New layout space").to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit(&label, vec![change])
            .map_err(|e| e.to_string())?;
        self.open_layout_space(id)?;
        Ok(id)
    }

    /// Opens layout space `id` in the 3D view, showing the view if hidden.
    pub fn open_layout_space(&mut self, id: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        doc.get(id)
            .filter(|o| o.class == layout_space::CLASS)
            .ok_or("the layout space no longer exists")?;
        self.view3d.open(id);
        // PRJ-054: one user at a time changes a layout space.
        self.lock_opened_page(id, "layout space");
        if !crate::dock::contains(&self.dock, crate::dock::Tab::View3d) {
            crate::dock::toggle_panel(&mut self.dock, &mut self.flyouts, crate::dock::Tab::View3d);
        }
        Ok(())
    }

    /// Deletes layout space `id` and its content (P3D-001, ADR-0119).
    pub fn delete_layout_space(&mut self, id: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        doc.get(id)
            .filter(|o| o.class == layout_space::CLASS)
            .ok_or("the layout space no longer exists")?;
        let changes = layout_space::delete(doc, id);
        let label = self.i18n.tr("Delete layout space").to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit(&label, changes)
            .map_err(|e| e.to_string())?;
        if self.view3d.layout_space == Some(id) {
            self.view3d.close();
        }
        Ok(())
    }

    /// The layout space's properties (P3D-002): name, description and structure blocks, in
    /// the block editing dialog with every property shown, since a new one has none filled.
    pub fn layout_space_properties(&mut self, id: ObjectId) {
        self.open_properties(id, false);
        if let Some(crate::state::Dialog::BlockEdit(d)) = self.dialog.as_mut() {
            d.mode = crate::property_panel::Mode::All;
        }
    }
}

enum Ask {
    New,
    Open(ObjectId),
    /// A layout space ctrl-clicked for the production-planning export (NEWS-019).
    ChooseSpace(ObjectId),
    Properties(ObjectId),
    Delete(ObjectId),
    /// An item clicked; with Ctrl added to the selection.
    Select(ObjectId, bool),
    Unite,
    /// Device logic (P3D-027…033).
    GenerateSurfaces(ObjectId),
    DefineArea(ObjectId),
    BasePoint(ObjectId, bool),
    MoveArea(ObjectId),
    RotateArea(ObjectId),
    TurnArea(ObjectId),
    ElementProperties(ObjectId),
    DeleteElement(ObjectId),
    /// Mechanics (T8.5).
    Enclosure(ObjectId),
    FreePanel(ObjectId),
    LengthItem(ObjectId),
    AdoptLength(ObjectId),
    ResizePanel(ObjectId),
    /// P3D-004.
    Hide(ObjectId),
    ShowSelection(ObjectId),
    DeleteItem(ObjectId),
    Supports(ObjectId),
    /// Routing (T8.7).
    RoutingPath,
    Generate,
    DeleteAutomatic,
    TogglePoints,
    ToggleNetwork,
    DefinePoint(ObjectId),
    RoutingDirection(ObjectId),
    /// T8.8.
    Route,
    DeleteRoutes,
    Track(Option<ObjectId>),
    /// T8.11.
    Duplicate(ObjectId),
    Rotate(ObjectId),
    ChangeLength(ObjectId),
    Group,
    Ungroup(ObjectId),
    LineUp,
    Fit,
    AuxLine,
    Measure,
    /// T8.12.
    UpdatePlacement(ObjectId),
    ExchangeSource(ObjectId),
    ExchangeWith(ObjectId),
    RenumberLegend,
    LockedArea(ObjectId),
    /// T8.23: a cut-out, cut-outs from a pattern, a restricted cut-out area.
    Cutout(ObjectId, bool),
    RestrictedArea(ObjectId),
    /// T8.13.
    Copy(ObjectId),
    Cut(ObjectId),
    Paste,
    SaveView(i64),
    UseView(i64),
    DeleteView(i64),
    ViewFlag(i64, &'static str, bool),
    /// T8.14.
    SaveMacro,
    InsertMacro(ObjectId),
    Attach(ObjectId),
    MountingList(ObjectId, bool),
    Interpret,
    Aid(crate::routing_aids_ui::AidAsk),
    Wiring(crate::wiring_tools3d_ui::WiringAsk),
    ApplyInterpretation(ObjectId),
    ToggleClearances,
}

/// The layout space navigator (P3D-001): the project's layout spaces with their
/// descriptions (P3D-002).
pub fn show(state: &mut AppState, ui: &mut eframe::egui::Ui) {
    use eframe::egui;
    let i = state.i18n.clone();
    if state.session().is_none() {
        ui.label(i.tr("No project is open."));
        return;
    }
    // Edited inside the tree while the session is borrowed; put back afterwards.
    let mut lui = std::mem::take(&mut state.logic_ui);
    let mut state_supports = state.place_ui.supports;
    let mut rui = std::mem::take(&mut state.routing_ui);
    let mut eui = std::mem::take(&mut state.edit3d_ui);
    let mut cui = std::mem::take(&mut state.layout_copy_ui);
    let mut mui = std::mem::take(&mut state.macro3d_ui);
    let mut aui = std::mem::take(&mut state.aids_ui);
    let mut wui = std::mem::take(&mut state.wiring_tools);
    let mut cutui = std::mem::take(&mut state.cutout_ui);
    if !wui.schemes_loaded {
        wui.schemes = state.bundling_schemes();
        wui.schemes_loaded = true;
    }
    let clipboard = state
        .layout_clipboard
        .as_ref()
        .map(|c| c.copy.name().to_string());
    let Some(s) = state.session() else {
        return;
    };
    let edit = state.can_edit();
    let macro_project = seized_core::macro_box::is_macro_project(&state.settings);
    let results = state.interpret_results.clone();
    let open = state.view3d.layout_space;
    let mut ask: Option<Ask> = None;
    if ui
        .add_enabled(edit, egui::Button::new(i.tr("New layout space")))
        .clicked()
    {
        ask = Some(Ask::New);
    }
    // P3D-007: paste the copied layout space, named automatically or as typed.
    if let Some(source) = &clipboard {
        ui.horizontal(|ui| {
            ui.label(format!("{}: {source}", i.tr("Source")));
            ui.checkbox(&mut cui.automatic, i.tr("Automatic layout space name"));
            ui.add_enabled(
                !cui.automatic,
                egui::TextEdit::singleline(&mut cui.target).desired_width(80.0),
            );
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut cui.overwrite, i.tr("Overwrite"));
            ui.checkbox(&mut cui.number, i.tr("Number"));
            if ui
                .add_enabled(edit, egui::Button::new(i.tr("Paste")))
                .clicked()
            {
                ask = Some(Ask::Paste);
            }
        });
    }
    // P3D-044: the selection (or every item) of the open layout space as a 3D macro.
    if open.is_some() {
        egui::CollapsingHeader::new(i.tr("3D macro")).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(i.tr("File"));
                ui.add(egui::TextEdit::singleline(&mut mui.file).desired_width(220.0));
            });
            ui.horizontal(|ui| {
                egui::ComboBox::from_label(i.tr("Variant"))
                    .selected_text(format!("{} {}", i.tr("Variant"), mui.variant))
                    .show_ui(ui, |ui| {
                        for l in seized_core::macros::LETTERS {
                            ui.selectable_value(&mut mui.variant, l, l.to_string());
                        }
                    });
                ui.checkbox(&mut mui.overwrite, i.tr("Overwrite"));
            });
            ui.horizontal(|ui| {
                ui.label(i.tr("Description"));
                ui.text_edit_singleline(&mut mui.description);
            });
            ui.horizontal(|ui| {
                ui.label(i.tr("Handle"));
                ui.add(egui::DragValue::new(&mut mui.handle.0));
                ui.add(egui::DragValue::new(&mut mui.handle.1));
                ui.add(egui::DragValue::new(&mut mui.handle.2));
            });
            if ui
                .add_enabled(edit, egui::Button::new(i.tr("Save as 3D macro")))
                .clicked()
            {
                ask = Some(Ask::SaveMacro);
            }
        });
    }
    // ADR-0133: routing aids of the open layout space.
    if let Some(space) = open {
        let aids = crate::routing_aids_ui::listed(&s.doc, space);
        if let Some(a) = crate::routing_aids_ui::section(ui, &mut aui, &i, edit, &aids) {
            ask = Some(Ask::Aid(a));
        }
        // ADR-0135: phase busbars, net optimisation and bundling.
        if let Some(a) = crate::wiring_tools3d_ui::section(ui, &mut wui, &i, edit) {
            ask = Some(Ask::Wiring(a));
        }
    }
    // P3D-034: the selected imported items interpreted from a template enclosure.
    if open.is_some() {
        egui::CollapsingHeader::new(i.tr("Automatic interpretation")).show(ui, |ui| {
            if ui
                .add_enabled(edit, egui::Button::new(i.tr("Automatic interpretation")))
                .clicked()
            {
                ask = Some(Ask::Interpret);
            }
            for r in &results {
                ui.horizontal(|ui| {
                    let name = s
                        .doc
                        .get(r.template)
                        .map(|o| seized_core::devices3d::label(&s.doc, o))
                        .unwrap_or_default();
                    ui.label(format!("{name}  {:.0} %", r.quota));
                    if ui
                        .add_enabled(edit, egui::Button::new(i.tr("OK")))
                        .clicked()
                    {
                        ask = Some(Ask::ApplyInterpretation(r.template));
                    }
                });
            }
        });
    }
    // P3D-010: the open layout space's ten view tiles.
    if let Some(space) = open {
        egui::CollapsingHeader::new(i.tr("Layout space views")).show(ui, |ui| {
            use seized_core::saved_views3d as sv;
            for n in 1..=sv::TILES {
                let view = sv::on_tile(&s.doc, space, n);
                ui.horizontal(|ui| {
                    let name = view.map_or_else(
                        || format!("{n}: {}", i.tr("empty")),
                        |v| format!("{n}: {}", v.text(sv::NAME_KEY)),
                    );
                    ui.label(name);
                    if ui
                        .add_enabled(edit, egui::Button::new(i.tr("Add current view")))
                        .clicked()
                    {
                        ask = Some(Ask::SaveView(n));
                    }
                    let Some(v) = view else { return };
                    if ui.button(i.tr("Use view")).clicked() {
                        ask = Some(Ask::UseView(n));
                    }
                    for (key, label, on) in [
                        (sv::USE_ANGLE_KEY, "Viewing angle", sv::uses_angle(v)),
                        (sv::USE_VISIBILITY_KEY, "Visibility", sv::uses_visibility(v)),
                    ] {
                        let mut x = on;
                        if ui
                            .add_enabled(edit, egui::Checkbox::new(&mut x, i.tr(label)))
                            .changed()
                        {
                            ask = Some(Ask::ViewFlag(n, key, x));
                        }
                    }
                    if ui
                        .add_enabled(edit, egui::Button::new(i.tr("Delete view")))
                        .clicked()
                    {
                        ask = Some(Ask::DeleteView(n));
                    }
                });
            }
        });
    }
    ui.separator();
    egui::ScrollArea::vertical().show(ui, |ui| {
        let spaces = layout_space::layout_spaces(&s.doc);
        if spaces.is_empty() {
            ui.label(i.tr("No layout spaces"));
        }
        for o in spaces {
            let chosen = state.layout_space_selection.contains(&o.id);
            let r = ui.selectable_label(open == Some(o.id) || chosen, layout_space::label(o));
            if r.double_clicked() {
                ask = Some(Ask::Open(o.id));
            } else if r.clicked() && ui.input(|i| i.modifiers.command) {
                // NEWS-019: ctrl-click picks layout spaces for the production-planning export.
                ask = Some(Ask::ChooseSpace(o.id));
            }
            crate::widgets::form_context_menu(&r, |ui| {
                if ui.button(i.tr("Open")).clicked() {
                    ask = Some(Ask::Open(o.id));
                    ui.close();
                }
                if ui.button(i.tr("Properties")).clicked() {
                    ask = Some(Ask::Properties(o.id));
                    ui.close();
                }
                if ui
                    .add_enabled(edit, egui::Button::new(i.tr("Delete")))
                    .clicked()
                {
                    ask = Some(Ask::Delete(o.id));
                    ui.close();
                }
                // P3D-007.
                if ui.button(i.tr("Copy")).clicked() {
                    ask = Some(Ask::Copy(o.id));
                    ui.close();
                }
                if ui
                    .add_enabled(edit, egui::Button::new(i.tr("Cut")))
                    .clicked()
                {
                    ask = Some(Ask::Cut(o.id));
                    ui.close();
                }
                // Placing enclosures and free panels (P3D-014, P3D-015).
                ui.separator();
                let m = &mut lui.mechanics;
                ui.horizontal(|ui| {
                    ui.label(i.tr("W × D × H"));
                    ui.add(egui::DragValue::new(&mut m.enclosure.0).range(60.0..=10_000.0));
                    ui.add(egui::DragValue::new(&mut m.enclosure.1).range(10.0..=10_000.0));
                    ui.add(egui::DragValue::new(&mut m.enclosure.2).range(60.0..=10_000.0));
                });
                ui.checkbox(&mut m.component_type, i.tr("Component-type enclosure"));
                if ui
                    .add_enabled(edit, egui::Button::new(i.tr("Enclosure")))
                    .clicked()
                {
                    ask = Some(Ask::Enclosure(o.id));
                    ui.close();
                }
                ui.horizontal(|ui| {
                    ui.label(i.tr("W × H × D"));
                    ui.add(egui::DragValue::new(&mut m.panel.0).range(1.0..=10_000.0));
                    ui.add(egui::DragValue::new(&mut m.panel.1).range(1.0..=10_000.0));
                    ui.add(egui::DragValue::new(&mut m.panel.2).range(0.5..=200.0));
                });
                if ui
                    .add_enabled(edit, egui::Button::new(i.tr("Free mounting panel")))
                    .clicked()
                {
                    ask = Some(Ask::FreePanel(o.id));
                    ui.close();
                }
                // Routing aids and the network (RTE-012, RTE-013, RTE-019).
                if open == Some(o.id) {
                    ui.separator();
                    let r = &mut rui;
                    ui.horizontal(|ui| {
                        ui.label(i.tr("From"));
                        ui.add(egui::DragValue::new(&mut r.path_start.0));
                        ui.add(egui::DragValue::new(&mut r.path_start.1));
                        ui.add(egui::DragValue::new(&mut r.path_start.2));
                    });
                    ui.horizontal(|ui| {
                        ui.label(i.tr("to"));
                        ui.add(egui::DragValue::new(&mut r.path_end.0));
                        ui.add(egui::DragValue::new(&mut r.path_end.1));
                        ui.add(egui::DragValue::new(&mut r.path_end.2));
                    });
                    // T8.11: two points for auxiliary lines and measuring.
                    ui.horizontal(|ui| {
                        for p in [&mut eui.point, &mut eui.point2] {
                            ui.add(egui::DragValue::new(&mut p.0));
                            ui.add(egui::DragValue::new(&mut p.1));
                            ui.add(egui::DragValue::new(&mut p.2));
                        }
                        ui.checkbox(&mut eui.ignore_z, i.tr("Ignore Z"));
                    });
                    for (enabled, label, a) in [
                        (edit, "Routing path", Ask::RoutingPath),
                        (edit, "Generate routing path network", Ask::Generate),
                        (edit, "Delete automatic routing paths", Ask::DeleteAutomatic),
                        (
                            true,
                            "Connection point designations and directions",
                            Ask::TogglePoints,
                        ),
                        (true, "Routing path network", Ask::ToggleNetwork),
                        (edit, "Route", Ask::Route),
                        (edit, "Delete route", Ask::DeleteRoutes),
                        (true, "Stop tracking", Ask::Track(None)),
                        (edit, "Auxiliary line", Ask::AuxLine),
                        (true, "Measure", Ask::Measure),
                        (edit, "Renumber legend items", Ask::RenumberLegend),
                        (true, "Mounting clearances", Ask::ToggleClearances),
                    ] {
                        if ui
                            .add_enabled(enabled, egui::Button::new(i.tr(label)))
                            .clicked()
                        {
                            ask = Some(a);
                            ui.close();
                        }
                    }
                }
            });
            // Its items (P3D-048), indented by how deep they are mounted.
            let items = seized_core::placement3d::items_in(&s.doc, o.id);
            for item in items {
                let mut depth = 0;
                let mut at = item.parent;
                while let Some(p) = at.filter(|p| *p != o.id) {
                    depth += 1;
                    at = s.doc.get(p).and_then(|x| x.parent);
                }
                // P3D-003: the designation after the nearest grouping sign.
                let name = seized_core::devices3d::label(&s.doc, item);
                let name = if name.is_empty() {
                    i.tr("(unnamed)").to_string()
                } else if seized_core::devices3d::hidden(&s.doc, item) {
                    format!("{name} ({})", i.tr("hidden"))
                } else {
                    name
                };
                let selected = state.selection3d.contains(&item.id);
                let r = ui
                    .horizontal(|ui| {
                        ui.add_space(16.0 * (depth + 1) as f32);
                        ui.selectable_label(selected, name)
                    })
                    .inner;
                if r.clicked() {
                    let add = ui.input(|inp| inp.modifiers.command);
                    ask = Some(Ask::Select(item.id, add));
                }
                crate::widgets::form_context_menu(&r, |ui| {
                    if ui
                        .add_enabled(
                            edit && state.selection3d.len() >= 2,
                            egui::Button::new(i.tr("Unite")),
                        )
                        .clicked()
                    {
                        ask = Some(Ask::Unite);
                        ui.close();
                    }
                    ui.separator();
                    // T8.11: editing.
                    ui.menu_button(i.tr("Edit"), |ui| {
                        let e = &mut eui;
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut e.total).range(2..=100));
                            ui.add(egui::DragValue::new(&mut e.spacing.0));
                            ui.add(egui::DragValue::new(&mut e.spacing.1));
                            ui.add(egui::DragValue::new(&mut e.spacing.2));
                            if ui
                                .add_enabled(edit, egui::Button::new(i.tr("Duplicate")))
                                .clicked()
                            {
                                ask = Some(Ask::Duplicate(item.id));
                                ui.close();
                            }
                        });
                        ui.horizontal(|ui| {
                            for p in [&mut e.axis_from, &mut e.axis_to] {
                                ui.add(egui::DragValue::new(&mut p.0));
                                ui.add(egui::DragValue::new(&mut p.1));
                                ui.add(egui::DragValue::new(&mut p.2));
                            }
                            ui.add(egui::DragValue::new(&mut e.angle).suffix("°"));
                            if ui
                                .add_enabled(edit, egui::Button::new(i.tr("Rotate around axis")))
                                .clicked()
                            {
                                ask = Some(Ask::Rotate(item.id));
                                ui.close();
                            }
                        });
                        if !item
                            .text(seized_core::mechanics3d::LENGTH_KIND_KEY)
                            .is_empty()
                        {
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(&mut e.length_delta).suffix(" mm"));
                                if ui
                                    .add_enabled(edit, egui::Button::new(i.tr("Change length")))
                                    .clicked()
                                {
                                    ask = Some(Ask::ChangeLength(item.id));
                                    ui.close();
                                }
                            });
                        }
                        if ui
                            .add_enabled(
                                edit && state.selection3d.len() >= 2,
                                egui::Button::new(i.tr("Group")),
                            )
                            .clicked()
                        {
                            ask = Some(Ask::Group);
                            ui.close();
                        }
                        if ui
                            .add_enabled(edit, egui::Button::new(i.tr("Ungroup")))
                            .clicked()
                        {
                            ask = Some(Ask::Ungroup(item.id));
                            ui.close();
                        }
                        if ui
                            .add_enabled(
                                edit && state.selection3d.len() >= 2,
                                egui::Button::new(i.tr("Line up")),
                            )
                            .clicked()
                        {
                            ask = Some(Ask::LineUp);
                            ui.close();
                        }
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut e.point.0));
                            ui.add(egui::DragValue::new(&mut e.point.1));
                            ui.add(egui::DragValue::new(&mut e.point.2));
                            if ui
                                .add_enabled(
                                    edit && !state.selection3d.is_empty(),
                                    egui::Button::new(i.tr("Fit")),
                                )
                                .clicked()
                            {
                                ask = Some(Ask::Fit);
                                ui.close();
                            }
                        });
                    });
                    // P3D-041.
                    if ui
                        .add_enabled(edit, egui::Button::new(i.tr("Update part placement")))
                        .clicked()
                    {
                        ask = Some(Ask::UpdatePlacement(item.id));
                        ui.close();
                    }
                    // P3D-046: a mounting list of its own.
                    let mut listed = seized_core::mounting_list::flagged(item);
                    if ui
                        .add_enabled(
                            edit,
                            egui::Checkbox::new(&mut listed, i.tr("Output in mounting list")),
                        )
                        .changed()
                    {
                        ask = Some(Ask::MountingList(item.id, listed));
                    }
                    // P3D-005: in a macro project, below the first selected item.
                    if macro_project
                        && ui
                            .add_enabled(edit, egui::Button::new(i.tr("Attach to selection")))
                            .clicked()
                    {
                        ask = Some(Ask::Attach(item.id));
                        ui.close();
                    }
                    // RTE-020: tracking the network from a duct.
                    if item.text(seized_core::mechanics3d::LENGTH_KIND_KEY)
                        == seized_core::mechanics3d::LengthKind::WireDuct.key()
                        && ui.button(i.tr("Routing path network tracking")).clicked()
                    {
                        ask = Some(Ask::Track(Some(item.id)));
                        ui.close();
                    }
                    // P3D-035: connection points and their routing direction.
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut rui.point_designation)
                                .desired_width(40.0),
                        );
                        ui.add(egui::DragValue::new(&mut rui.point_position.0));
                        ui.add(egui::DragValue::new(&mut rui.point_position.1));
                        ui.add(egui::DragValue::new(&mut rui.point_position.2));
                        if ui
                            .add_enabled(edit, egui::Button::new(i.tr("Define connection point")))
                            .clicked()
                        {
                            ask = Some(Ask::DefinePoint(item.id));
                            ui.close();
                        }
                    });
                    ui.horizontal(|ui| {
                        let shown =
                            seized_core::routing3d::RoutingDirection::ALL[rui.direction].label();
                        crate::widgets::choice(
                            ui,
                            ("routing_direction", item.id),
                            i.tr(shown),
                            |ui| {
                                for (k, d) in seized_core::routing3d::RoutingDirection::ALL
                                    .iter()
                                    .enumerate()
                                {
                                    ui.selectable_value(&mut rui.direction, k, i.tr(d.label()));
                                }
                            },
                        );
                        if ui
                            .add_enabled(edit, egui::Button::new(i.tr("Change routing direction")))
                            .clicked()
                        {
                            ask = Some(Ask::RoutingDirection(item.id));
                            ui.close();
                        }
                    });
                    ui.separator();
                    // P3D-017: a busbar system's supports, changed keeping what is on it.
                    if item.text(seized_core::function::DEFINITION_KEY)
                        == seized_core::devices3d::BUSBAR_SYSTEM_DEFINITION
                    {
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut state_supports).range(0..=20));
                            if ui
                                .add_enabled(edit, egui::Button::new(i.tr("Supports")))
                                .clicked()
                            {
                                ask = Some(Ask::Supports(item.id));
                                ui.close();
                            }
                        });
                        ui.separator();
                    }
                    if ui
                        .add_enabled(edit, egui::Button::new(i.tr("Hide")))
                        .clicked()
                    {
                        ask = Some(Ask::Hide(item.id));
                        ui.close();
                    }
                    if ui
                        .add_enabled(edit, egui::Button::new(i.tr("Show selection")))
                        .clicked()
                    {
                        ask = Some(Ask::ShowSelection(item.id));
                        ui.close();
                    }
                    if ui
                        .add_enabled(edit, egui::Button::new(i.tr("Delete")))
                        .clicked()
                    {
                        ask = Some(Ask::DeleteItem(item.id));
                        ui.close();
                    }
                    ui.separator();
                    if ui
                        .add_enabled(edit, egui::Button::new(i.tr("Generate mounting surfaces")))
                        .clicked()
                    {
                        ask = Some(Ask::GenerateSurfaces(item.id));
                        ui.close();
                    }
                    if ui
                        .add_enabled(edit, egui::Button::new(i.tr("Define placement area")))
                        .clicked()
                    {
                        ask = Some(Ask::DefineArea(item.id));
                        ui.close();
                    }
                    if seized_core::mechanics3d::panel_size(item).is_some() {
                        let editable =
                            seized_core::mechanics3d::panel_size_editable(&s.doc, item.id);
                        let m = &mut lui.mechanics;
                        ui.horizontal(|ui| {
                            ui.label(i.tr("W × H × D"));
                            ui.add(egui::DragValue::new(&mut m.panel.0).range(1.0..=10_000.0));
                            ui.add(egui::DragValue::new(&mut m.panel.1).range(1.0..=10_000.0));
                            ui.add(egui::DragValue::new(&mut m.panel.2).range(0.5..=200.0));
                            if ui
                                .add_enabled(edit && editable, egui::Button::new(i.tr("Resize")))
                                .on_disabled_hover_text(i.tr(
                                    "The size of a mounting panel with a part comes from the part",
                                ))
                                .clicked()
                            {
                                ask = Some(Ask::ResizePanel(item.id));
                                ui.close();
                            }
                        });
                    }
                    if !item
                        .text(seized_core::mechanics3d::LENGTH_KIND_KEY)
                        .is_empty()
                    {
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::DragValue::new(&mut lui.mechanics.adopt_offset).suffix(" mm"),
                            );
                            if ui
                                .add_enabled(edit, egui::Button::new(i.tr("Adopt length")))
                                .clicked()
                            {
                                ask = Some(Ask::AdoptLength(item.id));
                                ui.close();
                            }
                        });
                    }
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut lui.base_point_name)
                                .hint_text(i.tr("Base point name"))
                                .desired_width(140.0),
                        );
                        if ui
                            .add_enabled(edit, egui::Button::new(i.tr("Base point")))
                            .clicked()
                        {
                            ask = Some(Ask::BasePoint(item.id, false));
                            ui.close();
                        }
                    });
                });
                // The duplicate warning waits for an answer (P3D-032).
                if let Some((wid, _, text)) = &lui.warning
                    && *wid == item.id
                {
                    ui.colored_label(egui::Color32::from_rgb(200, 120, 0), text);
                    ui.horizontal(|ui| {
                        if ui.button(i.tr("Place anyway")).clicked() {
                            ask = Some(Ask::BasePoint(item.id, true));
                        }
                        if ui.button(i.tr("Rename")).clicked() {
                            ask = Some(Ask::Select(item.id, false));
                        }
                    });
                }
                // Its device logic (P3D-033).
                for el in seized_core::logic3d::of_item(&s.doc, item.id) {
                    let Some(kind) = seized_core::logic3d::kind(el) else {
                        continue;
                    };
                    let name = el.text(seized_core::logic3d::NAME_KEY);
                    let text = if name.is_empty() {
                        i.tr(kind.label()).to_string()
                    } else {
                        format!("{}: {name}", i.tr(kind.label()))
                    };
                    let r = ui
                        .horizontal(|ui| {
                            ui.add_space(16.0 * (depth + 2) as f32);
                            ui.label(text)
                        })
                        .inner;
                    crate::widgets::form_context_menu(&r, |ui| {
                        if kind == seized_core::logic3d::Kind::PlacementArea {
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(&mut lui.move_by).suffix(" mm"));
                                if ui
                                    .add_enabled(edit, egui::Button::new(i.tr("Move")))
                                    .clicked()
                                {
                                    ask = Some(Ask::MoveArea(el.id));
                                    ui.close();
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(&mut lui.rotate_by).suffix("°"));
                                if ui
                                    .add_enabled(edit, egui::Button::new(i.tr("Rotate")))
                                    .clicked()
                                {
                                    ask = Some(Ask::RotateArea(el.id));
                                    ui.close();
                                }
                            });
                            if ui
                                .add_enabled(edit, egui::Button::new(i.tr("Turn around")))
                                .clicked()
                            {
                                ask = Some(Ask::TurnArea(el.id));
                                ui.close();
                            }
                            ui.separator();
                        }
                        // Length-variable items by two points (P3D-016).
                        if kind == seized_core::logic3d::Kind::MountingSurface {
                            let m = &mut lui.mechanics;
                            let kinds = crate::mechanics3d_ui::LENGTH_KINDS;
                            let shown = kinds[m.length_kind].label();
                            crate::widgets::choice(ui, ("length_kind", el.id), i.tr(shown), |ui| {
                                for (k, lk) in kinds.iter().enumerate() {
                                    ui.selectable_value(&mut m.length_kind, k, i.tr(lk.label()));
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label(i.tr("Profile"));
                                ui.add(egui::DragValue::new(&mut m.profile.0).range(1.0..=500.0));
                                ui.add(egui::DragValue::new(&mut m.profile.1).range(1.0..=500.0));
                            });
                            ui.horizontal(|ui| {
                                ui.label(i.tr("From"));
                                ui.add(egui::DragValue::new(&mut m.start.0));
                                ui.add(egui::DragValue::new(&mut m.start.1));
                                ui.label(i.tr("to"));
                                ui.add(egui::DragValue::new(&mut m.end.0));
                                ui.add(egui::DragValue::new(&mut m.end.1));
                            });
                            if ui
                                .add_enabled(edit, egui::Button::new(i.tr("Place")))
                                .clicked()
                            {
                                ask = Some(Ask::LengthItem(el.id));
                                ui.close();
                            }
                            // P3D-044: the 3D macro of the navigator's file and variant, its
                            // handle at a point, turned in 90° steps.
                            ui.horizontal(|ui| {
                                ui.label(i.tr("Handle at"));
                                ui.add(egui::DragValue::new(&mut mui.point.0));
                                ui.add(egui::DragValue::new(&mut mui.point.1));
                                if ui.button(i.tr("Change rotation angle")).clicked() {
                                    mui.steps = (mui.steps + 1) % 4;
                                }
                                ui.label(format!("{}°", u32::from(mui.steps) * 90));
                            });
                            if ui
                                .add_enabled(edit, egui::Button::new(i.tr("Insert 3D macro")))
                                .clicked()
                            {
                                ask = Some(Ask::InsertMacro(el.id));
                                ui.close();
                            }
                            // P3D-020: the same two points as the corners of a locked area.
                            if ui
                                .add_enabled(edit, egui::Button::new(i.tr("Locked area")))
                                .clicked()
                            {
                                ask = Some(Ask::LockedArea(el.id));
                                ui.close();
                            }
                            // P3D-021: the same corners as a restricted cut-out area.
                            if ui
                                .add_enabled(
                                    edit,
                                    egui::Button::new(i.tr("Restricted cut-out area")),
                                )
                                .clicked()
                            {
                                ask = Some(Ask::RestrictedArea(el.id));
                                ui.close();
                            }
                            // P3D-019: a cut-out at the first point.
                            ui.menu_button(i.tr("Cut-out"), |ui| {
                                if let Some(pattern) =
                                    crate::drilling3d_ui::dialog(ui, &mut cutui, &i, edit)
                                {
                                    ask = Some(Ask::Cutout(el.id, pattern));
                                    ui.close();
                                }
                            });
                            ui.separator();
                        }
                        // P3D-042: exchange this surface's items with the one chosen first.
                        if kind == seized_core::logic3d::Kind::MountingSurface {
                            match lui.exchange_source {
                                Some(src) if src != el.id => {
                                    if ui
                                        .add_enabled(
                                            edit,
                                            egui::Button::new(
                                                i.tr("Exchange mounting surface with this"),
                                            ),
                                        )
                                        .clicked()
                                    {
                                        ask = Some(Ask::ExchangeWith(el.id));
                                        ui.close();
                                    }
                                }
                                _ => {
                                    if ui
                                        .add_enabled(
                                            edit,
                                            egui::Button::new(i.tr("Exchange mounting surface")),
                                        )
                                        .clicked()
                                    {
                                        ask = Some(Ask::ExchangeSource(el.id));
                                        ui.close();
                                    }
                                }
                            }
                        }
                        if ui.button(i.tr("Properties")).clicked() {
                            ask = Some(Ask::ElementProperties(el.id));
                            ui.close();
                        }
                        if ui
                            .add_enabled(edit, egui::Button::new(i.tr("Delete")))
                            .clicked()
                        {
                            ask = Some(Ask::DeleteElement(el.id));
                            ui.close();
                        }
                    });
                }
            }
        }
    });
    state.logic_ui = lui;
    state.place_ui.supports = state_supports;
    let r = &rui;
    let (start, end, designation, at, direction) = (
        seized_geom::view3d::v3(r.path_start.0, r.path_start.1, r.path_start.2),
        seized_geom::view3d::v3(r.path_end.0, r.path_end.1, r.path_end.2),
        r.point_designation.clone(),
        seized_geom::view3d::v3(r.point_position.0, r.point_position.1, r.point_position.2),
        seized_core::routing3d::RoutingDirection::ALL[r.direction],
    );
    state.routing_ui = rui;
    let e = eui.clone();
    state.edit3d_ui = eui;
    state.layout_copy_ui = cui;
    state.macro3d_ui = mui;
    state.aids_ui = aui;
    state.wiring_tools = wui;
    state.cutout_ui = cutui;
    let selection = {
        let doc = state.session().map(|s| &s.doc);
        doc.map(|d| crate::edit3d_ui::with_groups(d, &state.selection3d))
            .unwrap_or_default()
    };
    use crate::edit3d_ui::v;
    let r = match ask {
        Some(Ask::New) => state.new_layout_space().map(|_| ()),
        Some(Ask::Open(id)) => state.open_layout_space(id),
        Some(Ask::ChooseSpace(id)) => {
            let chosen = &mut state.layout_space_selection;
            match chosen.iter().position(|x| *x == id) {
                Some(k) => {
                    chosen.remove(k);
                }
                None => chosen.push(id),
            }
            Ok(())
        }
        Some(Ask::Properties(id)) => {
            state.layout_space_properties(id);
            Ok(())
        }
        Some(Ask::Delete(id)) => state.delete_layout_space(id),
        Some(Ask::Select(id, add)) => {
            state.logic_ui.warning = None;
            if !add {
                state.selection3d.clear();
            }
            if let Some(k) = state.selection3d.iter().position(|x| *x == id) {
                state.selection3d.remove(k);
            } else {
                state.selection3d.push(id);
            }
            Ok(())
        }
        Some(Ask::GenerateSurfaces(id)) => state.generate_mounting_surfaces(id).map(|_| ()),
        Some(Ask::DefineArea(id)) => state.define_placement_area(id).map(|_| ()),
        Some(Ask::BasePoint(id, anyway)) => {
            let name = state.logic_ui.base_point_name.clone();
            state.add_base_point(id, &name, anyway).map(|w| {
                state.logic_ui.warning = w.map(|w| (id, name, w));
            })
        }
        Some(Ask::MoveArea(id)) => {
            let v = state.logic_ui.move_by;
            state.move_placement_area(id, v)
        }
        Some(Ask::RotateArea(id)) => {
            let v = state.logic_ui.rotate_by;
            state.rotate_placement_area(id, v)
        }
        Some(Ask::TurnArea(id)) => state.turn_placement_area(id),
        Some(Ask::ElementProperties(id)) => {
            state.layout_space_properties(id);
            Ok(())
        }
        Some(Ask::DeleteElement(id)) => state.delete_logic_element(id),
        Some(Ask::Enclosure(space)) => {
            let m = state.logic_ui.mechanics.clone();
            let kind = if m.component_type {
                seized_core::mechanics3d::EnclosureType::Component
            } else {
                seized_core::mechanics3d::EnclosureType::Body
            };
            state.place_enclosure(space, m.enclosure, kind).map(|_| ())
        }
        Some(Ask::FreePanel(space)) => {
            let size = state.logic_ui.mechanics.panel;
            state.place_free_panel(space, size).map(|_| ())
        }
        Some(Ask::LengthItem(surface)) => {
            let m = state.logic_ui.mechanics.clone();
            state
                .place_length_item(
                    surface,
                    crate::mechanics3d_ui::LENGTH_KINDS[m.length_kind],
                    m.profile,
                    (m.start, m.end),
                )
                .map(|_| ())
        }
        Some(Ask::Supports(id)) => state.set_busbar_supports(id, state_supports),
        Some(Ask::RoutingPath) => state.add_routing_path(start, end).map(|_| ()),
        Some(Ask::Generate) => state.generate_network(),
        Some(Ask::DeleteAutomatic) => state.delete_automatic_paths(),
        Some(Ask::TogglePoints) => {
            state.view3d.show_points = !state.view3d.show_points;
            Ok(())
        }
        Some(Ask::ToggleNetwork) => {
            state.view3d.show_network = !state.view3d.show_network;
            Ok(())
        }
        Some(Ask::DefinePoint(id)) => state.define_connection_point(id, &designation, at),
        Some(Ask::RoutingDirection(id)) => state.change_routing_direction(&[id], direction),
        Some(Ask::Duplicate(id)) => state.duplicate_3d(id, e.total, v(e.spacing)),
        Some(Ask::Rotate(id)) => state.rotate_3d(id, v(e.axis_from), v(e.axis_to), e.angle),
        Some(Ask::ChangeLength(id)) => state.change_length_3d(id, e.length_delta),
        Some(Ask::Group) => state.group_3d(&selection),
        Some(Ask::Ungroup(id)) => state.ungroup_3d(id),
        Some(Ask::LineUp) => state.line_up_3d(&selection),
        Some(Ask::Fit) => state.fit_3d(&selection, v(e.point)),
        Some(Ask::AuxLine) => state.auxiliary_line_3d(v(e.point), v(e.point2)),
        Some(Ask::Measure) => {
            state.measure_3d(v(e.point), v(e.point2), e.ignore_z);
            Ok(())
        }
        Some(Ask::UpdatePlacement(id)) => state.update_part_placement(id),
        Some(Ask::ExchangeSource(id)) => {
            state.logic_ui.exchange_source = Some(id);
            Ok(())
        }
        Some(Ask::ExchangeWith(id)) => match state.logic_ui.exchange_source.take() {
            Some(src) => state.exchange_surfaces(src, id),
            None => Ok(()),
        },
        Some(Ask::RenumberLegend) => state.renumber_legend(10, 10),
        Some(Ask::LockedArea(surface)) => {
            let m = &state.logic_ui.mechanics;
            let (a, b) = (m.start, m.end);
            state.locked_area_3d(surface, a, b).map(|_| ())
        }
        Some(Ask::RestrictedArea(surface)) => {
            let m = &state.logic_ui.mechanics;
            let (a, b) = (m.start, m.end);
            state.restricted_area_3d(surface, a, b).map(|_| ())
        }
        Some(Ask::Cutout(surface, pattern)) => {
            let at = state.logic_ui.mechanics.start;
            if pattern {
                state.cutouts_from_pattern(surface, at).map(|_| ())
            } else {
                state.cutout_3d(surface, at).map(|_| ())
            }
        }
        Some(Ask::SaveMacro) => {
            let ids = selection.clone();
            state.save_3d_macro(&ids)
        }
        Some(Ask::InsertMacro(surface)) => state.place_3d_macro(surface).map(|_| ()),
        Some(Ask::Attach(id)) => match state.selection3d.first().copied() {
            Some(target) if target != id => state.attach_3d(id, target),
            _ => Err("Select the item to attach to first".into()),
        },
        Some(Ask::MountingList(id, on)) => state.flag_mounting_list(id, on),
        Some(Ask::Interpret) => state.interpret_selection().map(|_| ()),
        Some(Ask::Aid(a)) => state.run_aid(a),
        Some(Ask::Wiring(a)) => state.run_wiring_tool(a),
        Some(Ask::ApplyInterpretation(t)) => state.apply_interpretation(t).map(|_| ()),
        Some(Ask::Copy(id)) => state.copy_layout_space(id),
        Some(Ask::Cut(id)) => state.cut_layout_space(id),
        Some(Ask::Paste) => state.paste_layout_space().map(|_| ()),
        Some(Ask::SaveView(n)) => state.save_layout_view(n),
        Some(Ask::UseView(n)) => state.use_layout_view(n),
        Some(Ask::DeleteView(n)) => state.delete_layout_view(n),
        Some(Ask::ViewFlag(n, key, on)) => {
            state.set_layout_view(n, key, seized_core::value::Value::Bool(on))
        }
        Some(Ask::ToggleClearances) => {
            state.view3d.clearances = !state.view3d.clearances;
            Ok(())
        }
        Some(Ask::Route) => state.route_3d(None).map(|_| ()),
        Some(Ask::DeleteRoutes) => state.delete_routes_3d(),
        Some(Ask::Track(from)) => {
            state.view3d.tracking = from;
            Ok(())
        }
        Some(Ask::Hide(id)) => state.hide_3d(&[id]),
        Some(Ask::ShowSelection(id)) => state.show_selection_3d(id),
        Some(Ask::DeleteItem(id)) => state.delete_item_3d(id),
        Some(Ask::ResizePanel(item)) => {
            let size = state.logic_ui.mechanics.panel;
            state.resize_panel(item, size)
        }
        Some(Ask::AdoptLength(item)) => {
            let offset = state.logic_ui.mechanics.adopt_offset;
            state.adopt_length(item, offset).map(|_| ())
        }
        Some(Ask::Unite) => {
            let ids = state.selection3d.clone();
            state.unite_items(&ids).map(|_| ())
        }
        None => Ok(()),
    };
    if let Err(e) = r {
        state.status = e;
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    use seized_core::action::ActionDef;
    r.register(
        ActionDef::new(
            "data.layout_spaces_navigator",
            "Layout spaces",
            "Open the layout space navigator: the project's 3D layout spaces",
        ),
        |s: &mut AppState, _| {
            crate::dock::toggle_panel(&mut s.dock, &mut s.flyouts, crate::dock::Tab::LayoutSpaces);
            Ok(())
        },
    );
    r.enabled_when("data.layout_spaces_navigator", AppState::has_project);
    r.register(
        ActionDef::new(
            "layout_space.new",
            "New layout space",
            "Create a layout space with the next free number and open it in the 3D view",
        )
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, _| {
            s.new_layout_space()
                .map(|_| ())
                .map_err(crate::actions::fail)
        },
    );
    r.enabled_when("layout_space.new", AppState::can_edit);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn a_new_layout_space_shows_the_axes_and_two_get_consecutive_numbers() {
        // P3D-001 AC: the three axis colours from the isometric default view. P3D-002 AC:
        // consecutive numbers; the description in the tree. PRJ-025: the statistics count.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let a = s.new_layout_space().unwrap();
        assert_eq!(s.view3d.layout_space, Some(a));
        assert!(crate::dock::contains(&s.dock, crate::dock::Tab::View3d));
        assert_eq!(
            s.view3d.camera.view,
            seized_geom::view3d::Viewpoint::SouthWest.view()
        );
        // X red, Y green, Z blue.
        let colours: Vec<[f32; 4]> = s.view3d.scene.meshes.iter().map(|m| m.color).collect();
        let [x, y, z] = colours[..] else {
            panic!("{colours:?}")
        };
        assert!(x[0] > x[1] && x[0] > x[2] && y[1] > y[0] && y[1] > y[2]);
        assert!(z[2] > z[0] && z[2] > z[1]);
        let b = s.new_layout_space().unwrap();
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit(
                "d",
                vec![seized_core::command::Change::set(
                    b,
                    layout_space::DESCRIPTION_KEY,
                    seized_core::value::Value::Text("Enclosure A".into()),
                )],
            )
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let labels: Vec<String> = layout_space::layout_spaces(doc)
            .into_iter()
            .map(layout_space::label)
            .collect();
        assert_eq!(labels, ["1", "2 - Enclosure A"]);
        assert_eq!(
            crate::info_page::statistics_of(&s.session().unwrap().doc).layout_spaces,
            2
        );
        // Deleting the open one closes the view's scene.
        s.delete_layout_space(b).unwrap();
        assert_eq!(s.view3d.layout_space, None);
        assert!(s.view3d.scene.meshes.is_empty());
    }
}
