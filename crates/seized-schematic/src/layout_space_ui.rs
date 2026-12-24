//! Layout spaces in the application (T8.2, ADR-0119; spec P3D-001, P3D-002): the layout
//! space navigator with New, Open, Properties and Delete.

use seized_core::action::ActionRegistry;
use seized_core::devices3d::Entry;
use seized_core::layout_space;
use seized_core::object::ObjectId;

use crate::filter_ui::NavList;
use crate::panel_layout_ui::PartsFrom;
use crate::state::AppState;
use crate::{icons, nav_commands};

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
        // Its own window shows it (P3D-004), else the 3D view of the workspace.
        if crate::dock::contains(&self.dock, crate::dock::Tab::LayoutSpace(id)) {
            return self.open_layout_space_window(id);
        }
        self.activate_view3d(None);
        self.view3d.open(id);
        // PRJ-054: one user at a time changes a layout space.
        self.lock_opened_page(id, "layout space");
        if !crate::dock::contains(&self.dock, crate::dock::Tab::View3d) {
            crate::dock::toggle_panel(&mut self.dock, &mut self.flyouts, crate::dock::Tab::View3d);
        }
        Ok(())
    }

    /// Deletes layout space `id` and its content (P3D-001, ADR-0119).
    pub fn delete_layout_spaces(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut changes = Vec::new();
        for id in ids {
            doc.get(*id)
                .filter(|o| o.class == layout_space::CLASS)
                .ok_or("the layout space no longer exists")?;
            changes.extend(layout_space::delete(doc, *id));
        }
        let label = self.i18n.tr("Delete layout space").to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit(&label, changes)
            .map_err(|e| e.to_string())?;
        if self.view3d.layout_space.is_some_and(|o| ids.contains(&o)) {
            self.view3d.close();
        }
        Ok(())
    }

    /// The properties of a layout space (P3D-002) or of what lies in it, in the block editing
    /// dialog with every property shown, since a new one has none filled. Curves, ranges and
    /// cut-outs open their shape first (RTE-014, RTE-016, RTE-017).
    pub fn layout_space_properties(&mut self, id: ObjectId) {
        if !self.open_space_properties(id)
            && !self.open_aid_properties(id)
            && !self.open_area_properties(id)
        {
            self.block_properties(id);
        }
    }

    pub(crate) fn block_properties(&mut self, id: ObjectId) {
        self.open_properties(id, false);
        if let Some(crate::state::Dialog::BlockEdit(d)) = self.dialog.as_mut() {
            d.mode = crate::property_panel::Mode::All;
        }
    }
}

/// Configure representation (P3D-003): what item names show, here, in the 3D view and in its
/// lists alike.
pub(crate) fn representation_menu(
    state: &mut AppState,
    ui: &mut eframe::egui::Ui,
    i: &crate::i18n::I18n,
) {
    use seized_core::view3d_settings::REPRESENTATION_SETTING;
    ui.menu_button(i.tr("Configure representation"), |ui| {
        let text = state.settings.text(REPRESENTATION_SETTING).to_string();
        let shown: Vec<&str> = text.split(',').map(str::trim).collect();
        for (key, label) in seized_core::devices3d::REPRESENTATION {
            let mut on = shown.contains(&key);
            if ui.checkbox(&mut on, i.tr(label)).changed() {
                let keys: Vec<&str> = seized_core::devices3d::REPRESENTATION
                    .iter()
                    .map(|(k, _)| *k)
                    .filter(|k| if *k == key { on } else { shown.contains(k) })
                    .collect();
                state.keep_setting_3d(
                    REPRESENTATION_SETTING,
                    seized_core::value::Value::Text(keys.join(",")),
                );
            }
        }
    });
}

enum Ask {
    New,
    Open(ObjectId),
    OpenWindow(ObjectId),
    /// A layout space ctrl-clicked for the production-planning export (NEWS-019).
    ChooseSpace(ObjectId),
    Properties(ObjectId),
    MainElements(Vec<ObjectId>),
    /// Of the main function of an item's device and all its representations (P3D-004).
    PropertiesGlobal(ObjectId),
    GoTo(Vec<ObjectId>),
    Common(nav_commands::Common),
    Delete(ObjectId),
    /// An item clicked; with Ctrl added to the selection.
    Select(ObjectId, bool),
    /// A copper bundle clicked: its busbars (MFG-025).
    SelectBundle(ObjectId, bool),
    ActivateBundle(ObjectId, ObjectId),
    DeleteBundle(ObjectId),
    /// An action of the 3D view (ADR-0236).
    Run(&'static str),
    /// Device logic (P3D-027…033).
    GenerateSurfaces(ObjectId),
    DefineArea(ObjectId),
    /// The base point waiting for an answer to its warning placed after all.
    PlaceAnyway,
    MoveArea(ObjectId),
    RotateArea(ObjectId),
    TurnArea(ObjectId),
    ElementProperties(ObjectId),
    DeleteElement(ObjectId),
    /// Mechanics (T8.5).
    ResizePanel(ObjectId),
    /// P3D-004.
    Hide(ObjectId),
    ShowSelection(ObjectId),
    Supports(ObjectId),
    /// Routing (T8.7, T14.9).
    GeneratePattern(ObjectId),
    Track(Option<ObjectId>),
    /// T8.12.
    UpdatePlacement(Vec<ObjectId>),
    /// P3D-042.
    ExchangeParts(Vec<ObjectId>),
    EditLegend,
    /// T8.13.
    Copy(Vec<ObjectId>),
    Cut(Vec<ObjectId>),
    Paste,
    /// T8.14.
    SaveMacro,
    /// Only this mounting surface shown (P3D-012).
    Activate(ObjectId),
    /// Items below another one or their layout space (P3D-005).
    Attach(Vec<ObjectId>, ObjectId),
    /// P3D-044.
    CreateAssembly(Vec<ObjectId>),
    BreakUpAssembly(ObjectId),
    NewPlaceholder(ObjectId, Vec<ObjectId>),
    OpenPlaceholder(ObjectId),
    AssignValueSet(ObjectId),
    MountingList(ObjectId, bool),
    Interpret,
    Aid(crate::routing_aids_ui::AidAsk),
    ApplyInterpretation(ObjectId),
    ToggleClearances,
}

/// Items dragged in the tree (P3D-005).
#[derive(Debug, Clone)]
struct DraggedItems(Vec<ObjectId>);

/// What dragged items do on a row.
enum Dropping {
    Nothing,
    /// They are held over it.
    Hint(String),
    Dropped(Ask),
}

/// Row `r` of the tree takes items dropped on it below `target` where that is allowed; the
/// cursor and the status bar say so while they are over it.
fn attach_target(state: &AppState, r: &eframe::egui::Response, target: ObjectId) -> Dropping {
    use eframe::egui::CursorIcon;
    let Some(dragged) = r.dnd_hover_payload::<DraggedItems>() else {
        return Dropping::Nothing;
    };
    let ids = dragged.0.clone();
    if ids.contains(&target) {
        return Dropping::Nothing;
    }
    match state.attached_3d(&ids, target) {
        Ok(_) => {
            r.ctx.set_cursor_icon(CursorIcon::Grabbing);
            match crate::widgets::dropped::<DraggedItems>(r) {
                Some(_) => Dropping::Dropped(Ask::Attach(ids, target)),
                None => Dropping::Hint(state.i18n.tr("Attach here").to_string()),
            }
        }
        Err(e) => {
            r.ctx.set_cursor_icon(CursorIcon::NotAllowed);
            Dropping::Hint(state.i18n.tr(&e).to_string())
        }
    }
}

/// The name of a mounting aid, locked area or cut-out, quieter than the items. A double click
/// on it opens its properties, so it marks no word of it.
fn entry_label(ui: &mut eframe::egui::Ui, text: String) -> eframe::egui::Response {
    let quiet = ui.visuals().widgets.noninteractive.text_color();
    let text = eframe::egui::RichText::new(text).color(quiet);
    ui.add(
        eframe::egui::Label::new(text)
            .selectable(false)
            .sense(eframe::egui::Sense::click()),
    )
}

/// The icon of an entry `e` of the tree, faint when the item is hidden (P3D-003).
fn entry_icon(ui: &mut eframe::egui::Ui, i: &crate::i18n::I18n, e: Entry, hidden: bool) {
    let colour = if hidden {
        ui.visuals().weak_text_color()
    } else {
        ui.visuals().text_color()
    };
    icons::marker(ui, icons::ui::layout_entry(e), i.tr(e.label()), colour);
}

/// A menu entry running action `id`.
fn action(
    state: &AppState,
    ui: &mut eframe::egui::Ui,
    i: &crate::i18n::I18n,
    id: &'static str,
    ask: &mut Option<Ask>,
) {
    let label = state.actions.get(id).map_or("", |d| d.label);
    let button = eframe::egui::Button::new(i.tr(label));
    if ui.add_enabled(state.action_enabled(id), button).clicked() {
        *ask = Some(Ask::Run(id));
        ui.close();
    }
}

/// The copper bundles of layout space `space` with their busbars (MFG-025).
fn copper_bundles(
    state: &AppState,
    ui: &mut eframe::egui::Ui,
    i: &crate::i18n::I18n,
    space: ObjectId,
    ask: &mut Option<Ask>,
) {
    use eframe::egui;
    use seized_core::copper as cu;
    let Some(s) = state.session() else { return };
    let bundles = cu::bundles(&s.doc, space);
    if bundles.is_empty() {
        return;
    }
    let active = cu::active(&s.doc, space);
    let edit = state.can_edit();
    let title = egui::CollapsingHeader::new(i.tr("Copper bundles"));
    title.default_open(true).show(ui, |ui| {
        for b in bundles {
            let rails: Vec<ObjectId> = cu::rails_of(&s.doc, b.id).iter().map(|o| o.id).collect();
            let chosen = |id: &ObjectId| state.selection3d.contains(id);
            let mut name = b.text(cu::BUNDLE_NAME_KEY).to_string();
            if active == Some(b.id) {
                name = format!("{name} ({})", i.tr("active"));
            }
            let all = !rails.is_empty() && rails.iter().all(chosen);
            let r = ui.selectable_label(all, name);
            let add = ui.input(|inp| inp.modifiers.command);
            if r.double_clicked() {
                *ask = Some(Ask::GoTo(rails.clone()));
            } else if r.clicked() {
                *ask = Some(Ask::SelectBundle(b.id, add));
            }
            crate::widgets::form_context_menu(&r, |ui| {
                for (enabled, label, a) in [
                    (true, "Go to (graphic)", Ask::GoTo(rails.clone())),
                    (true, "Properties", Ask::Properties(b.id)),
                    (edit, "Activate", Ask::ActivateBundle(space, b.id)),
                    (edit, "Delete", Ask::DeleteBundle(b.id)),
                ] {
                    let button = egui::Button::new(i.tr(label));
                    if ui.add_enabled(enabled, button).clicked() {
                        *ask = Some(a);
                        ui.close();
                    }
                }
            });
            ui.indent(b.id, |ui| {
                for id in &rails {
                    let r = ui.selectable_label(chosen(id), state.item_name_3d(*id));
                    if r.double_clicked() {
                        *ask = Some(Ask::GoTo(vec![*id]));
                    } else if r.clicked() {
                        *ask = Some(Ask::Select(*id, add));
                    }
                }
            });
        }
    });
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
    crate::filter_ui::nav_selector(state, ui, NavList::LayoutSpaces);
    ui.horizontal(|ui| {
        state.layout_copy_ui.mode.bar(ui, &i);
        representation_menu(state, ui, &i);
    });
    // Edited inside the tree while the session is borrowed; put back afterwards.
    let mut lui = std::mem::take(&mut state.logic_ui);
    let mut state_supports = state.place_ui.supports;
    let copied = state.layout_clipboard.is_some();
    let listed = &state.layout_copy_ui.mode;
    let Some(s) = state.session() else {
        return;
    };
    let edit = state.can_edit();
    let macro_project = seized_core::macro_box::is_macro_project(&state.settings);
    let results = state.interpret_results.clone();
    let open = state.view3d.layout_space;
    let mut ask: Option<Ask> = None;
    let mut hint = None;
    let mut dropping = |d: Dropping, ask: &mut Option<Ask>| match d {
        Dropping::Nothing => {}
        Dropping::Hint(text) => hint = Some(text),
        Dropping::Dropped(a) => *ask = Some(a),
    };
    if ui
        .add_enabled(edit, egui::Button::new(i.tr("New layout space")))
        .clicked()
    {
        ask = Some(Ask::New);
    }
    // P3D-007.
    if copied
        && ui
            .add_enabled(edit, egui::Button::new(i.tr("Paste layout spaces…")))
            .clicked()
    {
        ask = Some(Ask::Paste);
    }
    // P3D-044.
    if open.is_some()
        && ui
            .add_enabled(edit, egui::Button::new(i.tr("Save as 3D macro…")))
            .on_hover_text(i.tr("The selected items, or the whole layout space"))
            .clicked()
    {
        ask = Some(Ask::SaveMacro);
    }
    // ADR-0133: routing aids of the open layout space.
    if let Some(space) = open {
        let aids = crate::routing_aids_ui::listed(&i, &s.doc, space);
        if let Some(a) = crate::routing_aids_ui::section(ui, &i, edit, &aids, &state.selection3d) {
            ask = Some(Ask::Aid(a));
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
    ui.separator();
    egui::ScrollArea::vertical().show(ui, |ui| {
        let spaces = layout_space::layout_spaces(&s.doc);
        if spaces.is_empty() {
            ui.label(i.tr("No layout spaces"));
        }
        for o in spaces {
            let chosen = state.layout_space_selection.contains(&o.id);
            // The layout spaces chosen when this is one of them, else this one.
            let these = || match chosen {
                true => state.layout_space_selection.clone(),
                false => vec![o.id],
            };
            let r = ui
                .horizontal(|ui| {
                    icons::badge(ui, icons::ui::LAYOUT_SPACE, i.tr("Layout space"));
                    ui.selectable_label(open == Some(o.id) || chosen, layout_space::label(o))
                })
                .inner;
            if macro_project && edit {
                dropping(attach_target(state, &r, o.id), &mut ask);
            }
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
                if ui.button(i.tr("Open in new window")).clicked() {
                    ask = Some(Ask::OpenWindow(o.id));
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
                // P3D-004.
                if open == Some(o.id) {
                    ui.menu_button(i.tr("Show"), |ui| {
                        for id in [
                            "view3d.show_all",
                            "view3d.only_mounting_panels",
                            "view3d.only_doors",
                            "view3d.only_copper",
                        ] {
                            action(state, ui, &i, id, &mut ask);
                        }
                    });
                }
                // PAGE-045.
                if open == Some(o.id) || chosen {
                    action(state, ui, &i, "file.export_3d_pdf", &mut ask);
                }
                // P3D-007.
                if ui.button(i.tr("Copy")).clicked() {
                    ask = Some(Ask::Copy(these()));
                    ui.close();
                }
                if ui
                    .add_enabled(edit, egui::Button::new(i.tr("Cut")))
                    .clicked()
                {
                    ask = Some(Ask::Cut(these()));
                    ui.close();
                }
                // P3D-041.
                if ui
                    .add_enabled(edit, egui::Button::new(i.tr("Update main elements")))
                    .clicked()
                {
                    ask = Some(Ask::MainElements(these()));
                    ui.close();
                }
                // RTE-019: of the layout spaces chosen, each its own network.
                if chosen || open == Some(o.id) {
                    action(state, ui, &i, "routing3d.generate", &mut ask);
                    // P3D-011.
                    action(state, ui, &i, "view3d.simplified", &mut ask);
                }
                // Routing aids and the network (RTE-012, RTE-013).
                if open == Some(o.id) {
                    ui.separator();
                    for id in [
                        "view3d.routing_path",
                        "routing3d.delete_automatic",
                        "view.connection_points_3d",
                        "view.connection_directions_3d",
                        "view.routing_network_3d",
                        "view.routing_paths_3d",
                        "view.fill_3d",
                        "routing3d.route",
                        "routing3d.delete_routes",
                    ] {
                        action(state, ui, &i, id, &mut ask);
                    }
                    for (enabled, label, a) in [
                        (true, "Stop tracking", Ask::Track(None)),
                        (edit, "Edit legend item…", Ask::EditLegend),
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
            // P3D-044: its placeholder objects, which only the tree shows.
            if !listed.list {
                for p in s
                    .doc
                    .children(o.id)
                    .filter(|p| seized_core::placeholder::is(p))
                {
                    let r = ui
                        .horizontal(|ui| {
                            ui.add_space(16.0);
                            entry_icon(ui, &i, Entry::Placeholder, false);
                            let name = p.text(seized_core::placeholder::NAME_KEY);
                            entry_label(ui, name.to_string())
                        })
                        .inner;
                    if r.double_clicked() {
                        ask = Some(Ask::OpenPlaceholder(p.id));
                    }
                    crate::widgets::form_context_menu(&r, |ui| {
                        for (enabled, label, a) in [
                            (true, "Properties", Ask::OpenPlaceholder(p.id)),
                            (edit, "Assign value set…", Ask::AssignValueSet(p.id)),
                            (edit, "Delete", Ask::DeleteElement(p.id)),
                        ] {
                            if ui
                                .add_enabled(enabled, egui::Button::new(i.tr(label)))
                                .clicked()
                            {
                                ask = Some(a);
                                ui.close();
                            }
                        }
                    });
                }
            }
            // Its items (P3D-048), indented by how deep they are mounted.
            let mut items = seized_core::placement3d::items_in(&s.doc, o.id);
            if state.nav_filtered(NavList::LayoutSpaces) {
                let mut kept = std::collections::HashSet::new();
                for item in items
                    .iter()
                    .filter(|x| state.nav_passes(NavList::LayoutSpaces, x))
                {
                    kept.insert(item.id);
                    // The tree keeps what the item is mounted on, down from the layout space.
                    let mut at = item.parent.filter(|_| !listed.list);
                    while let Some(p) = at.filter(|p| *p != o.id && kept.insert(*p)) {
                        at = s.doc.get(p).and_then(|x| x.parent);
                    }
                }
                items.retain(|x| kept.contains(&x.id));
            }
            if listed.list {
                items.retain(|x| listed.shows(x.id));
                items.sort_by_cached_key(|x| state.item_name_3d(x.id));
            }
            if !listed.list && open == Some(o.id) {
                copper_bundles(state, ui, &i, o.id, &mut ask);
            }
            for item in items {
                let mut depth = 0;
                let mut at = item.parent.filter(|_| !listed.list);
                while let Some(p) = at.filter(|p| *p != o.id) {
                    depth += 1;
                    at = s.doc.get(p).and_then(|x| x.parent);
                }
                let name = state.item_name_3d(item.id);
                let hidden = seized_core::devices3d::hidden(&s.doc, item);
                let name = if hidden {
                    format!("{name} ({})", i.tr("hidden"))
                } else {
                    name
                };
                let selected = state.selection3d.contains(&item.id);
                let r = ui
                    .horizontal(|ui| {
                        ui.add_space(16.0 * (depth + 1) as f32);
                        entry_icon(ui, &i, Entry::of(item), hidden);
                        ui.selectable_label(selected, name)
                    })
                    .inner;
                // P3D-005: the structure of a macro project is changed by dragging.
                if macro_project && edit && !listed.list {
                    let r = r.interact(egui::Sense::drag());
                    if r.drag_started() {
                        r.dnd_set_drag_payload(DraggedItems(match selected {
                            true => state.selection3d.clone(),
                            false => vec![item.id],
                        }));
                    }
                    dropping(attach_target(state, &r, item.id), &mut ask);
                }
                if r.double_clicked() {
                    ask = Some(Ask::GoTo(vec![item.id]));
                } else if r.clicked() {
                    let add = ui.input(|inp| inp.modifiers.command);
                    ask = Some(Ask::Select(item.id, add));
                }
                // The menu's commands work on the selection: it takes in the item clicked.
                if r.secondary_clicked() && !selected {
                    ask = Some(Ask::Select(item.id, false));
                }
                crate::widgets::form_context_menu(&r, |ui| {
                    let these = if selected {
                        state.selection3d.clone()
                    } else {
                        vec![item.id]
                    };
                    for (label, a) in [
                        ("Go to (graphic)", Ask::GoTo(these.clone())),
                        ("Properties", Ask::Properties(item.id)),
                        ("Properties (global)", Ask::PropertiesGlobal(item.id)),
                    ] {
                        if ui.button(i.tr(label)).clicked() {
                            ask = Some(a);
                            ui.close();
                        }
                    }
                    let rows = nav_commands::Rows::Items3d;
                    if let Some(c) = nav_commands::menu(ui, &i, &these, rows, Some(listed)) {
                        ask = Some(Ask::Common(c));
                    }
                    ui.separator();
                    ui.menu_button(i.tr("Edit"), |ui| {
                        for id in crate::tools3d_ui::EDIT {
                            action(state, ui, &i, id, &mut ask);
                        }
                    });
                    // P3D-041.
                    if ui
                        .add_enabled(edit, egui::Button::new(i.tr("Update part placement")))
                        .clicked()
                    {
                        ask = Some(Ask::UpdatePlacement(these.clone()));
                        ui.close();
                    }
                    if seized_core::exchange3d::is_enclosure(item)
                        && ui
                            .add_enabled(edit, egui::Button::new(i.tr("Exchange parts…")))
                            .clicked()
                    {
                        ask = Some(Ask::ExchangeParts(these.clone()));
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
                        let target = state.selection3d.first().copied();
                        ask = target.map(|t| Ask::Attach(vec![item.id], t));
                        ui.close();
                    }
                    // P3D-044.
                    if macro_project {
                        let node = seized_core::assembly3d::is(item);
                        let (label, a) = match node {
                            true => ("Break up assembly", Ask::BreakUpAssembly(item.id)),
                            false => ("Create assembly", Ask::CreateAssembly(these.clone())),
                        };
                        if ui
                            .add_enabled(edit, egui::Button::new(i.tr(label)))
                            .clicked()
                        {
                            ask = Some(a);
                            ui.close();
                        }
                        if ui
                            .add_enabled(edit, egui::Button::new(i.tr("New placeholder object")))
                            .clicked()
                        {
                            ask = Some(Ask::NewPlaceholder(o.id, these.clone()));
                            ui.close();
                        }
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
                    action(state, ui, &i, "view3d.connection_point", &mut ask);
                    action(state, ui, &i, "view3d.connection_point_direction", &mut ask);
                    ui.menu_button(i.tr("Change routing direction"), |ui| {
                        for (id, _) in crate::routing3d_ui::ROUTING_DIRECTIONS {
                            action(state, ui, &i, id, &mut ask);
                        }
                    });
                    if ui
                        .button(i.tr("Generate connection point pattern"))
                        .clicked()
                    {
                        ask = Some(Ask::GeneratePattern(item.id));
                        ui.close();
                    }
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
                });
                // The duplicate warning waits for an answer (P3D-032).
                if let Some((wid, _, _, text)) = &lui.warning
                    && *wid == item.id
                {
                    ui.colored_label(egui::Color32::from_rgb(200, 120, 0), text);
                    ui.horizontal(|ui| {
                        if ui.button(i.tr("Place anyway")).clicked() {
                            ask = Some(Ask::PlaceAnyway);
                        }
                        if ui.button(i.tr("Rename")).clicked() {
                            ask = Some(Ask::Select(item.id, false));
                        }
                    });
                }
                if listed.list {
                    continue;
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
                            if state.view3d.active_surface == Some(el.id) {
                                let tip = i.tr("Activated mounting surface");
                                icons::badge(ui, icons::ui::MOUNTING_SURFACE_ACTIVE, tip);
                            } else {
                                entry_icon(ui, &i, Entry::Logic(kind), false);
                            }
                            entry_label(ui, text)
                        })
                        .inner;
                    if r.double_clicked() {
                        ask = Some(Ask::ElementProperties(el.id));
                    }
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
                        if kind == seized_core::logic3d::Kind::MountingSurface
                            && ui.button(i.tr("Activate directly")).clicked()
                        {
                            ask = Some(Ask::Activate(el.id));
                            ui.close();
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
                    // Its locked areas and cut-outs (P3D-003).
                    for (o, entry, place) in seized_core::devices3d::on_surface(&s.doc, el.id) {
                        let r = ui
                            .horizontal(|ui| {
                                ui.add_space(16.0 * (depth + 3) as f32);
                                entry_icon(ui, &i, entry, false);
                                entry_label(ui, format!("{} {place}", i.tr(entry.label())))
                            })
                            .inner;
                        if r.double_clicked() {
                            ask = Some(Ask::ElementProperties(o.id));
                        }
                        crate::widgets::form_context_menu(&r, |ui| {
                            if ui.button(i.tr("Properties")).clicked() {
                                ask = Some(Ask::ElementProperties(o.id));
                                ui.close();
                            }
                            if ui
                                .add_enabled(edit, egui::Button::new(i.tr("Delete")))
                                .clicked()
                            {
                                ask = Some(Ask::DeleteElement(o.id));
                                ui.close();
                            }
                        });
                    }
                }
            }
        }
    });
    state.logic_ui = lui;
    state.place_ui.supports = state_supports;
    if hint.is_some() {
        state.drag_hint = hint;
    }
    let r = match ask {
        // P3D-004: New asks for the properties of the layout space.
        Some(Ask::New) => state
            .new_layout_space()
            .map(|id| state.layout_space_properties(id)),
        Some(Ask::Open(id)) => state.open_layout_space(id),
        Some(Ask::OpenWindow(id)) => state.open_layout_space_window(id),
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
        Some(Ask::PropertiesGlobal(id)) => {
            state.open_component_global(id);
            Ok(())
        }
        Some(Ask::GoTo(ids)) => state.go_to_items_3d(&ids),
        Some(Ask::Common(c)) => {
            nav_commands::run(
                state,
                c,
                Some(|s| (&mut s.layout_copy_ui.mode, &mut s.selection3d)),
            );
            Ok(())
        }
        Some(Ask::Delete(id)) => state.delete_layout_spaces(&[id]),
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
        Some(Ask::SelectBundle(id, add)) => {
            state.select_copper_bundle(id, add);
            Ok(())
        }
        Some(Ask::ActivateBundle(space, id)) => {
            let change = seized_core::copper::activate(space, id);
            state.commit_3d("Activate copper bundle", vec![change])
        }
        Some(Ask::DeleteBundle(id)) => {
            state.select_copper_bundle(id, false);
            state.delete_selected_3d()
        }
        Some(Ask::GenerateSurfaces(id)) => state.generate_mounting_surfaces(id).map(|_| ()),
        Some(Ask::DefineArea(id)) => state.define_placement_area(id).map(|_| ()),
        Some(Ask::PlaceAnyway) => match state.logic_ui.warning.take() {
            Some((id, name, frame, _)) => state.add_base_point(id, &name, &frame, true).map(|_| ()),
            None => Ok(()),
        },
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
        Some(Ask::Supports(id)) => state.set_busbar_supports(id, state_supports),
        Some(Ask::GeneratePattern(id)) => state.generate_point_pattern(id),
        Some(Ask::Run(id)) => {
            state.pending_action = Some((id.into(), seized_core::action::ActionContext::new()));
            Ok(())
        }
        Some(Ask::MainElements(spaces)) => {
            state.ask_update_main_elements(PartsFrom::LayoutSpaces(spaces));
            Ok(())
        }
        Some(Ask::UpdatePlacement(ids)) => state.ask_update_placements(&ids),
        Some(Ask::ExchangeParts(ids)) => state.ask_exchange_enclosures(&ids),
        Some(Ask::SaveMacro) => state.ask_save_3d_macro(),
        Some(Ask::Activate(surface)) => {
            state.activate_surface(surface);
            Ok(())
        }
        Some(Ask::EditLegend) => match state.view3d.layout_space {
            Some(space) => state.open_legend_edit(space),
            None => Err("Open a layout space".into()),
        },
        Some(Ask::Attach(ids, target)) => state.attach_3d(&ids, target),
        Some(Ask::CreateAssembly(ids)) => state.create_assembly(&ids),
        Some(Ask::BreakUpAssembly(id)) => state.break_up_assembly(id),
        Some(Ask::NewPlaceholder(space, ids)) => {
            state.create_placeholder_3d(space, &ids).map(|_| ())
        }
        Some(Ask::OpenPlaceholder(id)) => {
            state.open_placeholder(id);
            Ok(())
        }
        Some(Ask::AssignValueSet(id)) => state.ask_assign_value_set(vec![id]),
        Some(Ask::MountingList(id, on)) => state.flag_mounting_list(id, on),
        Some(Ask::Interpret) => state.interpret_selection().map(|_| ()),
        Some(Ask::Aid(a)) => state.run_aid(a),
        Some(Ask::ApplyInterpretation(t)) => state.apply_interpretation(t).map(|_| ()),
        Some(Ask::Copy(ids)) => state.copy_layout_spaces(&ids),
        Some(Ask::Cut(ids)) => state.cut_layout_spaces(&ids),
        Some(Ask::Paste) => state.ask_paste_layout_spaces(),
        Some(Ask::ToggleClearances) => {
            state.view3d.clearances = !state.view3d.clearances;
            Ok(())
        }
        Some(Ask::Track(from)) => {
            state.view3d.tracking = from;
            Ok(())
        }
        Some(Ask::Hide(id)) => state.hide_3d(&[id]),
        Some(Ask::ShowSelection(id)) => state.show_selection_3d(id),
        Some(Ask::ResizePanel(item)) => {
            let size = state.logic_ui.mechanics.panel;
            state.resize_panel(item, size)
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
        s.delete_layout_spaces(&[b]).unwrap();
        assert_eq!(s.view3d.layout_space, None);
        assert!(s.view3d.scene.meshes.is_empty());
    }
}
