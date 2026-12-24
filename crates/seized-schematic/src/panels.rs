//! Dockable panel contents: page editors, graphical preview; navigator and properties are
//! in their own modules.

use eframe::egui;
use seized_core::object::ObjectId;
use seized_core::page::PageRef;

use crate::dock::Tab;
use crate::state::AppState;

/// GED-022: the view toggles marking cable connection points and external targets.
pub const SHOW_CABLE_POINTS_SETTING: &str = "user.graphics.show_cable_connection_points";
pub const SHOW_EXTERNAL_TARGETS_SETTING: &str = "user.graphics.show_external_targets";

/// The line between two points whose middle is measured (GED-065).
const MIDDLE_LINE: egui::Color32 = egui::Color32::from_rgb(0xf5, 0x7c, 0x00);

/// Renders a docked panel.
pub fn show(state: &mut AppState, ui: &mut egui::Ui, tab: Tab) {
    state.in_window(tab.title(), |state| contents(state, ui, tab));
}

fn contents(state: &mut AppState, ui: &mut egui::Ui, tab: Tab) {
    match tab {
        Tab::Pages => crate::navigator::show(state, ui),
        Tab::Properties => crate::property_panel::show(state, ui),
        Tab::Editor => empty_editor(state, ui),
        Tab::Page(id) => page_editor(state, ui, id),
        Tab::Preview => preview(state, ui),
        Tab::Layers => crate::layer_ui::show(state, ui),
        Tab::Navigator(n) => crate::project_groups_ui::navigator(state, ui, n),
        Tab::Devices => crate::device_nav::show(state, ui),
        Tab::TerminalStrips => crate::strip_ui::show(state, ui),
        Tab::Plugs => crate::plug_ui::show(state, ui),
        Tab::Cables => crate::cable_nav::show(state, ui),
        Tab::Bom => crate::bom_nav::show(state, ui),
        Tab::Messages => crate::messages_ui::show(state, ui),
        Tab::Plc => crate::plc_nav::show(state, ui),
        Tab::InsertCenter => crate::insert_center::show(state, ui),
        Tab::Connections => crate::connection_nav::show(state, ui),
        Tab::InterruptionPoints => crate::interruption_ui::show(state, ui),
        Tab::Potentials => crate::potential_ui::show(state, ui),
        Tab::Macros => crate::macro_nav::show(state, ui),
        Tab::Placeholders => crate::placeholder_nav::show(state, ui),
        Tab::PanelLayout => crate::panel_layout_nav::show(state, ui),
        Tab::Preplanning => crate::segment_nav_ui::show(state, ui),
        Tab::Topology => crate::topology_nav::show(state, ui),
        Tab::Harnesses => crate::harness_nav::show(state, ui),
        Tab::SegmentTemplates => crate::segment_template_ui::show(state, ui),
        Tab::Pipings => crate::piping_ui::show(state, ui),
        Tab::LayoutSpaces => crate::layout_space_ui::show(state, ui),
        Tab::LayoutViews => crate::saved_views_ui::show(state, ui),
        Tab::HarnessTasks => crate::harness_tasks_ui::show(state, ui),
        Tab::MountingLayout3d => crate::mounting_nav::show(state, ui),
        Tab::WiringManager => crate::wiring3d_ui::show(state, ui),
        Tab::View3d => crate::view_windows3d_ui::show(state, ui, None),
        Tab::LayoutSpace(id) => crate::view_windows3d_ui::show(state, ui, Some(id)),
        Tab::ProjectOptions => crate::options_nav::show(state, ui),
        Tab::Comments => crate::comment_ui::show(state, ui),
        Tab::ConfigLibraries => crate::config_workbench_ui::libraries(state, ui),
        Tab::ConfigProjects => crate::config_workbench_ui::projects(state, ui),
        Tab::ConfigProperties => crate::config_workbench_ui::properties(state, ui),
        Tab::ConfigLog => crate::config_tools_ui::log(state, ui),
        Tab::ConfigSearch => crate::config_tools_ui::search(state, ui),
        Tab::ConfigAnalysis => crate::config_tools_ui::analysis(state, ui),
        Tab::ConfigExchange => crate::config_exchange_ui::view(state, ui),
        Tab::ConfigJobServer => crate::job_server_ui::view(state, ui),
        Tab::ConfigEditor(id) => crate::config_workbench_ui::editor(state, ui, id),
        Tab::ConfigProject(id) => crate::config_workbench_ui::project_window(state, ui, id),
        Tab::ConfigForm(id, page) => crate::config_form_ui::show(state, ui, id, page),
        Tab::ConfigFormSource(id) => crate::config_form_source_ui::show(state, ui, id),
    }
}

fn empty_editor(state: &AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    ui.centered_and_justified(|ui| {
        ui.heading(i.tr("Double-click a page in the navigator to open it."));
    });
}

/// What an editor shows of its page: title (full name and description), whether it is a
/// logic page, the page scale and sheet, and its coordinates (GED-003, GED-004).
struct PageFacts {
    title: String,
    /// Its plot frame as drawn (ADR-0014).
    frame: seized_io::scene::FrameView,
    logic: bool,
    scale: f64,
    coords: seized_core::coords::PageCoords,
}

fn page_facts(state: &AppState, id: ObjectId) -> Option<PageFacts> {
    let doc = &state.session()?.doc;
    let o = doc.get(id)?;
    let p = PageRef(o);
    let frame = seized_io::scene::frame_view(
        doc,
        &p,
        &state.page_structure,
        state.project.as_ref().map(|pr| pr.root),
        &state.display_format(),
        state.page_index().and_then(|ix| ix.sheet_number(id)),
        &|c| state.i18n.tr(c).to_string(),
    );
    Some(PageFacts {
        frame,
        title: format!(
            "{}  {}",
            p.full_name(&state.page_structure),
            p.description(&state.lang, &state.source_lang())
        ),
        logic: p.page_type().is_logical(),
        scale: p.scale(),
        coords: seized_core::coords::PageCoords {
            base: state
                .base_point
                .filter(|(page, _)| *page == id)
                .map(|b| b.1),
            ..p.coords(doc)
        },
    })
}

/// The graphical editor of one page, with its own status bar (UI-013). The current page draws
/// with `state.canvas`; other visible page tabs keep their own view in `state.canvases`.
pub fn page_editor(state: &mut AppState, ui: &mut egui::Ui, id: ObjectId) {
    let Some(facts) = page_facts(state, id) else {
        // A page of another open project: it is edited once its project is current
        // (T1.28; making it current on display would flip between split editors).
        if let Some(p) = state.project_of(id).filter(|_| state.session().is_some()) {
            let path = p.path.clone();
            let name = seized_store::project_file::project_name(p);
            let i = state.i18n.clone();
            ui.vertical_centered(|ui| {
                ui.add_space(40.0);
                ui.label(format!(
                    "{} {name}",
                    i.tr("This page belongs to the project")
                ));
                if ui.button(i.tr("Make it the current project")).clicked() {
                    match state.make_current(&path) {
                        Ok(()) => state.focus_page(id),
                        Err(e) => state.report_error(e),
                    }
                }
            });
        }
        return;
    };
    // HDOC-010: a harness drawing has grid switches of its own.
    let board_grid = state.board_grid(id);
    let show_grid = state.canvas.show_grid;
    let current = state.selected_page == Some(id);
    let mut view = if current {
        std::mem::take(&mut state.canvas)
    } else {
        let mut v = state.canvases.remove(&id).unwrap_or_default();
        v.show_grid = show_grid;
        v
    };
    if let Some(g) = board_grid {
        view.show_grid = g.shown;
        view.snap_grid = g.snaps;
    }
    view.grid_mm = facts.coords.grid_mm as f32;
    view.cad_wheel = state.settings.text("user.graphics.scroll") == "CAD";
    view.invert_zoom = state
        .settings
        .bool(seized_core::settings::INVERT_ZOOM_SETTING);
    // TRM-022: placing a terminal tells which strip it joins; GED-074: placing parts, the
    // position on their mounting panel.
    let hint = view.pick_point().and_then(|c| {
        let at = state.constrain(geom(c));
        state.terminal_hint(id, at).or_else(|| {
            let d = state.position_on_panel(id, at)?;
            Some(format!(
                "{}: X {}  Y {}",
                state.i18n.tr("Mounting panel"),
                state.fmt_length(d.x),
                state.fmt_length(d.y)
            ))
        })
    });
    let asked = egui::Panel::bottom(("editor_status", id))
        .resizable(false)
        .show(ui, |ui| {
            editor_status_bar(state, ui, &mut view, &facts, hint)
        })
        .inner;
    if let Some(g) = asked.grid
        && let Err(e) = state.set_page_grid(id, g)
    {
        state.status = e;
    }
    if let Some(g) = asked.store_grid
        && let Err(e) = state.store_grid_size(g)
    {
        state.status = e;
    }
    if asked.toggle_design_mode {
        state.design_mode = !state.design_mode;
    }
    if asked.toggle_quick_snap {
        state.quick_snap = !state.quick_snap;
    }
    if asked.toggle_input_box {
        let on = state.settings.bool("user.graphics.input_box_2d");
        if let Err(e) = state.set_setting(
            "user.graphics.input_box_2d",
            seized_core::value::Value::Bool(!on),
        ) {
            state.status = e;
        }
    }
    let mut entry = None;
    let content = state.page_content(id).unwrap_or_default();
    egui::CentralPanel::no_frame().show(ui, |ui| {
        // The rubber band: selected elements being dragged, else the command's.
        let overlay = match (view.move_from, view.cursor_mm) {
            (Some(from), Some(to)) => {
                let t = seized_geom::Transform::translate(geom(to) - geom(from));
                match &view.move_placed {
                    // A property text alone: its outline (DEV-040).
                    Some(placed) => content
                        .items
                        .iter()
                        .filter(|it| it.placed.as_ref() == Some(placed))
                        .filter(|it| state.element_selection.contains(it.id))
                        .map(|it| it.outline().transform(&t))
                        .collect(),
                    // DEV-022: the lines the moved components would get.
                    None => {
                        let mut v: Vec<_> = state
                            .selected_shapes(id)
                            .iter()
                            .map(|s| s.transform(&t))
                            .collect();
                        v.extend(state.autoconnect_preview(id, geom(to), Some(t)));
                        v
                    }
                }
            }
            _ => match view.pick_point() {
                // DEV-022: a multi-connect drag shows every symbol it would place.
                Some(c)
                    if let Some(v) =
                        state.definition_point_drag_preview(id, state.constrain(geom(c))) =>
                {
                    v
                }
                Some(c)
                    if let Some(v) = state.multi_connect_preview(id, state.constrain(geom(c))) =>
                {
                    v
                }
                // PRE-047: whether the click adds the line or takes it out.
                Some(c) if let Some(v) = state.route_sign(id, geom(c), view.tolerance_mm()) => v,
                // PRE-021: the component the click would take.
                Some(c) if state.tools.active == crate::tools::Tool::AssignSegment => {
                    let target = state.segment_target(id, geom(c), view.tolerance_mm());
                    content
                        .items
                        .iter()
                        .filter(|it| Some(it.id) == target)
                        .map(|it| it.outline().into_owned())
                        .collect()
                }
                Some(c) if state.tools.active.is_running() => {
                    let cursor = state.constrain(geom(c));
                    let construct = state
                        .board_preview(id, cursor, view.tolerance_mm())
                        .or_else(|| state.construct_preview(id, cursor));
                    construct
                        .or_else(|| state.construction_preview(cursor))
                        .unwrap_or_else(|| {
                            let subject = state.tool_subject(id);
                            let mut v = state.tools.active.preview(cursor, &subject);
                            v.extend(state.autoconnect_preview(id, cursor, None));
                            v
                        })
                }
                _ => Vec::new(),
            },
        };
        // The texts' fonts from their slots (GED-053).
        let fonts: std::collections::HashMap<_, _> = content
            .items
            .iter()
            .chain(&content.background)
            .filter_map(|it| {
                let t = it.text.as_ref()?;
                Some((it.id, state.text_font(ui.ctx(), t.font, t.bold, t.italic)?))
            })
            .collect();
        // The images' textures (GED-043): a missing file shows as its frame and path.
        let images: std::collections::HashMap<_, _> = content
            .items
            .iter()
            .chain(&content.background)
            .filter_map(|it| {
                let file = it.image.as_ref()?;
                let path = state.image_path(file)?;
                Some((file.clone(), state.images.texture(ui.ctx(), &path)))
            })
            .collect();
        // GED-022: the connection points the view toggles mark.
        let point_arrows: Vec<(egui::Pos2, seized_core::symbol::Direction)> = state
            .session()
            .map(|s| {
                seized_core::connection::marked_points(
                    &s.doc,
                    id,
                    state.settings.bool(SHOW_CABLE_POINTS_SETTING),
                    state.settings.bool(SHOW_EXTERNAL_TARGETS_SETTING),
                )
            })
            .unwrap_or_default()
            .into_iter()
            .map(|p| (egui::pos2(p.at.x as f32, p.at.y as f32), p.direction))
            .collect();
        // RPT-007: the page's messages, by where their objects lie.
        let message_marks: Vec<(egui::Pos2, seized_core::check::Category)> = state
            .session()
            .map(|s| seized_core::check::messages(&s.doc))
            .unwrap_or_default()
            .into_iter()
            .filter(|m| m.page == Some(id) && m.object.is_some())
            .filter_map(|m| {
                let (x, y) = m.at?;
                Some((egui::pos2(x as f32, y as f32), m.category))
            })
            .collect();
        let none = indexmap::IndexSet::new();
        let selected = if state.element_selection.page == Some(id) {
            &state.element_selection.ids
        } else {
            &none
        };
        // HDOC-066: nailboards and cable drawings have a paper of their own.
        let paper = state
            .project_doc()
            .ok()
            .and_then(|d| {
                let drawing = seized_core::harness_nailboard::of_page(d, id)?;
                seized_core::harness_project::kind(d.get(drawing)?)
            })
            .map(|kind| match kind {
                seized_core::harness_project::DocKind::CableDrawing => {
                    seized_core::harness_prefs::CABLE_DRAWING_SETTING
                }
                _ => seized_core::harness_prefs::NAILBOARD_SETTING,
            });
        let look = crate::canvas::Look::of(&state.settings, paper);
        let mut tracked = vec![state.tracking_preview(id, look.background())];
        tracked.extend(state.route_preview(id, look.background()));
        if let (crate::tools::Tool::Dimension(d), Some(c)) = (&state.tools.active, view.cursor_mm) {
            let line = d.middle_line(state.constrain(geom(c)));
            tracked.extend(line.map(|l| (vec![l], MIDDLE_LINE)));
        }
        // MCP-002: what an agent changed stays marked for three seconds.
        let agent_marked: &[seized_core::object::ObjectId] = match &state.agent_marks {
            Some((ids, at)) if at.elapsed() < std::time::Duration::from_secs(3) => ids,
            _ => &[],
        };
        let grouping = state.settings.bool(seized_core::groups::GROUPING_SETTING);
        let doc = state.session().map(|s| &s.doc);
        let unit_of = |id| doc.map_or(id, |d| seized_core::groups::unit_of(d, id, grouping));
        let scene = crate::canvas::Scene {
            content: &content,
            overlay: &overlay,
            tracked: &tracked,
            selected,
            marked: agent_marked,
            unit_of: &unit_of,
            along: &|e| state.drawn_along(id, e),
            pointed: &state.board_tree.pointed,
            highlightable: &|_| true,
            handles: true,
            window: view.window_from.zip(view.cursor_mm),
            base: facts
                .coords
                .base
                .map(|b| egui::pos2(b.x as f32, b.y as f32)),
            look,
            crosshairs: state.settings.text("user.graphics.cursor") == "crosshairs",
            insertion_points: state.settings.bool("user.graphics.show_insertion_points"),
            point_arrows: &point_arrows,
            text_box_mm: {
                let w = state.settings.dec("project.graphics.text_box_width");
                let h = state.settings.dec("project.graphics.text_box_height");
                (w > 0.0 || h > 0.0).then_some((w, h))
            },
            fonts: &fonts,
            images: &images,
            greeking: state.settings.int(seized_core::settings::GREEKING_SETTING) as f32,
            qr_shift_jis: state.qr_shift_jis(),
            message_marks: &message_marks,
        };
        let (response, hovered) = view.show(ui, &facts.frame, &scene);
        let canvas_rect = response.rect;
        // Object snap (GED-011): while a command runs, the mouse is drawn to the points of
        // nearby elements, found from this frame's cursor: a click right after a quick move
        // takes the point under it, not the one before (the marker shows from the next frame).
        // Perpendicular and tangent points come from the command's last point.
        // GED-019: quick snap while Q is held comes before object snap.
        let quick = state.quick_snap
            && state.tools.active.is_running()
            && view.key_cursor.is_none()
            && ui.input(|i| i.key_down(egui::Key::Q));
        view.snap_target = match view.cursor_mm {
            Some(c) if quick => state.quick_snap_target(id, geom(c), view.tolerance_mm()),
            Some(c)
                if view.snap_objects
                    && view.key_cursor.is_none()
                    && state.tools.active.is_running()
                    && !state.tools.active.places_connection_points()
                    && !state.tools.pick_element =>
            {
                crate::snap::find(
                    &content,
                    geom(c),
                    2.0 * view.tolerance_mm(),
                    state.tools.active.reference(),
                )
                .map(|h| (h.at, h.kind))
            }
            _ => None,
        };

        // The keyboard cursor's step: the increment (GED-016, GED-040).
        let (sx, sy) = crate::grid::Increment::from_settings(&state.settings).step_mm(
            facts.coords.grid_mm,
            !facts.coords.system.is_logical(),
            view.snaps(),
        );
        let step = egui::vec2(sx as f32, sy as f32);
        // The editing frame first: Enter and Esc in it are its own (GED-070).
        crate::text_ui::direct_edit_ui(state, ui, &view, id);
        // UI-022: functions dropped from the device navigator are placed here.
        if let Some(dragged) =
            crate::widgets::dropped::<crate::device_nav::DraggedFunctions>(&response)
        {
            state.drop_functions(id, dragged.0.clone());
        }
        // PRE-020: rows of the pre-planning navigator are placed here.
        if let Some(d) =
            crate::widgets::dropped::<crate::segment_nav_ui::DraggedSegments>(&response)
        {
            state.focus_page(id);
            if let Err(e) = state.drop_preplanned(&d.items) {
                state.status = e;
            }
        }
        // PRE-030: a segment template dropped here makes a segment and places it.
        if let Some(t) =
            crate::widgets::dropped::<crate::segment_template_ui::DraggedTemplates>(&response)
            && let Some(t) = t.0.first()
        {
            state.focus_page(id);
            if let Err(e) = state.drop_template_on_page(*t) {
                state.status = e;
            }
        }
        // UI-022, FUN-027: a part dropped here inserts its device; with Ctrl+Shift held it
        // starts assigning the part to devices (FUN-016).
        if let Some(part) =
            crate::widgets::dropped::<crate::device_insert_ui::DraggedPart>(&response)
        {
            let assign = ui.input(|i| i.modifiers.command && i.modifiers.shift);
            if assign {
                state.start_tool(crate::tools::Tool::AssignPart {
                    part: (part.0.clone(), part.1.clone()),
                });
            } else if let Err(e) = state.insert_device(&part.0, &part.1) {
                state.status = e;
            }
        }
        // PRE-021: the segment being assigned hangs on the cursor.
        if state.tools.active == crate::tools::Tool::AssignSegment
            && let (Some(at), Some(text)) = (view.cursor_mm, state.assigning_text())
        {
            ui.painter().text(
                view.screen_of(at) + egui::vec2(12.0, 12.0),
                egui::Align2::LEFT_TOP,
                text,
                egui::FontId::proportional(13.0),
                ui.visuals().strong_text_color(),
            );
        }
        editor_input(state, ui, &response, &mut view, id, current, step);
        // GED-008: a window zoom shows its area here; GED-007: zoom changes are steps in
        // the view history.
        if let Some((page, a, b)) = state.zoom_request
            && page == id
        {
            state.zoom_request = None;
            let p = |q: seized_geom::Point| egui::pos2(q.x as f32, q.y as f32);
            view.zoom_to(p(a), p(b));
        }
        if let Some((zoom, pan)) = view.zoom_from.take() {
            state.views.record(crate::view_history::View {
                page: id,
                zoom,
                pan,
            });
        }
        // Where the pointer is over this editor: a file dropped there lands there (GED-043).
        if response.hovered()
            && let Some(at) = view.cursor_mm
        {
            state.editor_pointer = Some((id, geom(at)));
        }
        // GED-002: resting on an element shows what it is (unless switched off, GED-049),
        // next to the pointer: the editor is one large widget, below which a plain tooltip
        // would sit.
        if let Some(it) = hovered
            .filter(|_| state.settings.bool("user.graphics.tooltip"))
            .and_then(|h| content.items.iter().find(|it| it.id == h))
        {
            let b = it.outline().bounds();
            let tip = state.element_tooltip(it.id).unwrap_or_else(|| {
                format!(
                    "{} ({:.1} x {:.1} mm)",
                    state.i18n.tr(state
                        .session()
                        .and_then(|s| s.doc.get(it.id))
                        .map_or(it.shape.kind_name(), seized_core::graphics::kind_name)),
                    b.width(),
                    b.height()
                )
            });
            response.on_hover_text_at_pointer(tip);
        }
        if ui.ui_contains_pointer() && ui.input(|i| i.pointer.any_pressed()) {
            state.focus_page(id);
        }
        // The input box (GED-013) next to the cursor of the current editor.
        if current {
            let at = view
                .pick_point()
                .map_or(canvas_rect.center(), |p| view.screen_of(p));
            let free = view.has_keys
                && !ui.ctx().memory(|m| m.focused().is_some())
                && !egui::Popup::is_any_open(ui.ctx())
                && state.dialog.is_none();
            entry = crate::coord_input::input_box(state, ui, at, free);
        }
    });
    // UI-046: the editors of a project whose group has a colour get a border of it.
    if let Some(c) = state.project_color() {
        ui.painter().rect_stroke(
            ui.max_rect(),
            0.0,
            egui::Stroke::new(crate::project_groups_ui::EDGE, c),
            egui::StrokeKind::Inside,
        );
    }
    if let Some(g) = board_grid {
        use seized_core::harness_board_layers as bl;
        let shown = std::mem::replace(&mut view.show_grid, show_grid);
        let switched: Vec<(&str, bool)> = [
            (bl::GLOBAL_GRID_KEY, g.shown, shown),
            (bl::GLOBAL_SNAP_KEY, g.snaps, view.snap_grid),
        ]
        .into_iter()
        .filter(|(_, was, now)| was != now)
        .map(|(key, _, now)| (key, now))
        .collect();
        if !switched.is_empty()
            && let Err(e) = state.set_board_grid(id, &switched)
        {
            state.report_error(e);
        }
    }
    if current {
        state.canvas = view;
        if let Some((text, ctrl)) = entry
            && let Err(e) = state.input_entry(id, &text, ctrl)
        {
            state.status = e;
        }
    } else {
        // The grid is shown or hidden for all editors alike.
        if view.show_grid != show_grid {
            state.canvas.show_grid = view.show_grid;
        }
        state.canvases.insert(id, view);
    }
}

fn geom(p: egui::Pos2) -> seized_geom::Point {
    seized_geom::pt(f64::from(p.x), f64::from(p.y))
}

/// What the user does in an editor with the active command (T2.4): a click picks a point; the
/// keyboard cursor moves by the grid and Enter picks (GED-005); Space completes a polyline;
/// Esc and the pop-up menu cancel (GED-033).
fn editor_input(
    state: &mut AppState,
    ui: &egui::Ui,
    response: &egui::Response,
    view: &mut crate::canvas::CanvasView,
    page: ObjectId,
    current: bool,
    step: egui::Vec2,
) {
    let running = state.tools.active.is_running();
    if running && response.hovered() {
        // A construction shows its own cursor (GED-035).
        let icon = if state.tools.construction.is_some() {
            egui::CursorIcon::Alias
        } else {
            egui::CursorIcon::Crosshair
        };
        ui.ctx().set_cursor_icon(icon);
    }
    let mut result = Ok(());
    let ctrl = ui.input(|i| i.modifiers.command);
    let tol = view.tolerance_mm();
    // GED-045: a hand over a link while Ctrl is held.
    if !running
        && ctrl
        && response.hovered()
        && let Some(p) = view.cursor_mm
        && let Some((id, placed, jump)) = state.page_content(page).and_then(|c| {
            c.hit(geom(p), tol)
                .map(|it| (it.id, it.link.clone(), it.jump))
        })
        && (placed.is_some() || jump.is_some() || state.is_link(id))
    {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    state.shift_held = ui.input(|i| i.modifiers.shift);
    // HPRJ-065: interactive visibility takes the clicks and Esc.
    if current && !running && state.board_reveals(page) {
        let hit = || {
            let p = view.cursor_mm?;
            Some(state.page_content(page)?.hit(geom(p), tol)?.id)
        };
        if response.clicked()
            && let Some(e) = hit()
        {
            result = state.reveal_on_board(page, e, true);
        } else if response.secondary_clicked()
            && let Some(e) = hit()
        {
            result = state.reveal_on_board(page, e, false);
        } else if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            state.board_view.interactive = false;
        }
        if let Err(e) = result {
            state.status = state.i18n.tr(&e).to_string();
        }
        return;
    }
    if response.clicked() {
        view.has_keys = true;
        match view.cursor_mm {
            Some(p) if running => {
                let at = if state.tools.active.picks_elements() {
                    geom(p)
                } else {
                    view.mouse_point(p)
                };
                result = state.pick_with(page, at, tol, ctrl);
            }
            // GED-045: Ctrl+click opens a hyperlink (or a QR code's address); EDT-012: on an
            // embedded contact image's reference, its counterpart.
            Some(p)
                if ctrl
                    && state
                        .page_content(page)
                        .and_then(|c| {
                            c.hit(geom(p), tol)
                                .map(|it| (it.id, it.link.clone(), it.jump))
                        })
                        .is_some_and(|(id, link, jump)| match (jump, link) {
                            (Some(f), _) => match state.go_to_function(f) {
                                Ok(()) => true,
                                Err(e) => {
                                    state.status = e;
                                    false
                                }
                            },
                            // GED-045: a property value placed as a hyperlink.
                            (None, Some(document)) => state.open_document(&document),
                            (None, None) => state.open_link(id),
                        }) => {}
            // GED-023: click selects, Ctrl+click toggles, a click on nothing clears.
            Some(p) => {
                // GED-070: a click on the one selected text edits it in place, like
                // renaming a file, unless a double-click follows.
                // GED-071: on a component, the property text clicked.
                let selected_text = state
                    .page_content(page)
                    .and_then(|c| {
                        c.hit(geom(p), tol)
                            .filter(|it| it.text.is_some())
                            .map(|it| (it.id, it.placed.clone()))
                    })
                    .filter(|(id, _)| {
                        state.element_selection.ids.len() == 1
                            && state.element_selection.page == Some(page)
                            && state.element_selection.contains(*id)
                    });
                let shift = ui.input(|i| i.modifiers.shift);
                state.select_at(page, geom(p), tol, ctrl, shift);
                // GED-089: Shift+click on the text of a GRAFCET element edits it.
                if shift
                    && !ctrl
                    && let Some(text) = state.grafcet_text_at(page, geom(p), tol)
                {
                    state.start_direct_edit(text, None);
                } else if let Some((id, placed)) = selected_text
                    && !ctrl
                {
                    state.pending_direct_edit = Some((id, placed, ui.input(|i| i.time)));
                }
            }
            None => {}
        }
    }
    // The slow click's wait for a double-click (GED-070).
    if let Some((id, placed, at)) = state.pending_direct_edit.clone() {
        let now = ui.input(|i| i.time);
        let delay = ui.ctx().options(|o| o.input_options.max_double_click_delay);
        if now - at >= delay {
            state.pending_direct_edit = None;
            if state.element_selection.contains(id) {
                state.start_direct_edit(id, placed);
            }
        } else {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(delay - (now - at)));
        }
    }
    // A double-click on a block opens the block's properties: its members are not edited
    // one by one (GED-028, GED-056); a block made of one component and graphics opens the
    // component, whose behaviour the block leaves unchanged.
    let on_block = state.selected_block().is_some();
    if !running && response.double_clicked() && on_block {
        state.pending_direct_edit = None;
        match state
            .selected_block()
            .and_then(|b| state.block_component(b))
        {
            Some(f) => state.open_component(f),
            None => state.open_block_dialog(),
        }
    }
    // A double-click on any part of a component opens its properties (DEV-039); in a
    // group, the function the group's properties go to (GED-012).
    let component_hit = view.cursor_mm.and_then(|p| {
        let id = state.page_content(page)?.hit(geom(p), tol)?.id;
        state.properties_target(id)
    });
    // EDT-031: a double-click on a structure box opens its identifiers.
    let structure_box_hit = view.cursor_mm.and_then(|p| {
        let id = state.page_content(page)?.hit(geom(p), tol)?.id;
        let doc = &state.session()?.doc;
        (doc.get(id)?.class == seized_core::boxes::STRUCTURE_BOX_CLASS).then_some(id)
    });
    // MAC-005: a double-click on a macro box opens its Macro box tab.
    let macro_box_hit = view.cursor_mm.and_then(|p| {
        let id = state.page_content(page)?.hit(geom(p), tol)?.id;
        let doc = &state.session()?.doc;
        seized_core::macro_box::is(doc.get(id)?).then_some(id)
    });
    // PRE-022: a double-click on a placed segment opens its properties.
    let segment_hit = view.cursor_mm.and_then(|p| {
        let id = state.page_content(page)?.hit(geom(p), tol)?.id;
        let doc = &state.session()?.doc;
        seized_core::segment_graphics::is(doc.get(id)?).then_some(id)
    });
    if !running
        && !on_block
        && response.double_clicked()
        && let Some(id) = segment_hit
    {
        state.pending_direct_edit = None;
        state.open_placed_segment(id);
    }
    // P3D-050: a double-click on a model view, or on what it drew, opens its properties.
    let view_hit = view
        .cursor_mm
        .filter(|_| response.double_clicked() && !running && !on_block)
        .and_then(|p| {
            let id = state.page_content(page)?.hit(geom(p), tol)?.id;
            let doc = &state.session()?.doc;
            seized_core::model_view::view_of(doc, doc.get(id)?)
        });
    let on_block = on_block || view_hit.is_some();
    if let Some(id) = view_hit {
        state.pending_direct_edit = None;
        state.open_model_view(id);
    }
    // MAC-019: a double-click on a placeholder object opens its tab.
    let placeholder_hit = view.cursor_mm.and_then(|p| {
        let id = state.page_content(page)?.hit(geom(p), tol)?.id;
        let doc = &state.session()?.doc;
        seized_core::placeholder::is(doc.get(id)?).then_some(id)
    });
    if !running
        && !on_block
        && response.double_clicked()
        && let Some(id) = placeholder_hit
    {
        state.pending_direct_edit = None;
        state.open_placeholder(id);
    }
    if !running
        && !on_block
        && response.double_clicked()
        && let Some(id) = macro_box_hit
    {
        state.pending_direct_edit = None;
        state.open_macro_box(id);
    }
    if !running
        && !on_block
        && response.double_clicked()
        && let Some(id) = structure_box_hit
    {
        state.pending_direct_edit = None;
        state.open_structure_box(id);
    }
    if !running
        && !on_block
        && response.double_clicked()
        && let Some(id) = component_hit
    {
        state.pending_direct_edit = None;
        state.open_component(id);
    }
    // CON-015, CON-017, CON-027, CON-047, CON-049, PRE-046: a double-click on an
    // interruption point, a bundle connection point or a connection, net, potential or
    // piping definition point opens its properties.
    let connection_point_hit = view.cursor_mm.and_then(|p| {
        let id = state.page_content(page)?.hit(geom(p), tol)?.id;
        let o = state.session()?.doc.get(id)?;
        (o.class == seized_core::definition_point::CLASS
            || seized_core::net::is(o)
            || seized_core::potential::is(o)
            || seized_core::bundle::is(o)
            || seized_core::interruption::is(o)
            || seized_core::piping::is(o))
        .then_some(id)
    });
    if !running
        && !on_block
        && response.double_clicked()
        && let Some(id) = connection_point_hit
    {
        state.pending_direct_edit = None;
        state.open_properties(id, false);
    }
    // CON-007: a double-click on a junction lists its variants (not for angles).
    let junction_hit = view.cursor_mm.and_then(|p| {
        let id = state.page_content(page)?.hit(geom(p), tol)?.id;
        state.junction_dialog(id)
    });
    if !running
        && !on_block
        && response.double_clicked()
        && let Some(d) = junction_hit
    {
        state.pending_direct_edit = None;
        state.dialog = Some(crate::state::Dialog::Junction(d));
    }
    // MD-020: a double-click on a connection point of a symbol being edited opens it.
    let symbol_point_hit = view.cursor_mm.and_then(|p| {
        let id = state.page_content(page)?.hit(geom(p), tol)?.id;
        state.point_dialog(id)
    });
    let symbol_point_hit = symbol_point_hit.filter(|_| !running && !on_block);
    let on_symbol_point = symbol_point_hit.is_some();
    if response.double_clicked()
        && let Some(d) = symbol_point_hit
    {
        state.pending_direct_edit = None;
        state.dialog = Some(crate::state::Dialog::SymbolPoint(d));
    }
    // MD-036, MD-037, MD-039, MD-040: a double-click on an element of a form being edited
    // opens its dialog. Looked up on the double-click only: a next form's dialog reads the
    // forms folder.
    let form_element_hit = view
        .cursor_mm
        .filter(|_| response.double_clicked() && !running && !on_block)
        .and_then(|p| {
            let id = state.page_content(page)?.hit(geom(p), tol)?.id;
            state.form_element_dialog(id)
        });
    let on_form_element = form_element_hit.is_some();
    if let Some(d) = form_element_hit {
        state.pending_direct_edit = None;
        state.dialog = Some(d);
    }
    let on_block = on_block
        || component_hit.is_some()
        || structure_box_hit.is_some()
        || on_symbol_point
        || on_form_element;
    // A double-click on a QR code opens its content (GED-047).
    if !running
        && !on_block
        && response.double_clicked()
        && let Some(p) = view.cursor_mm
        && let Some(id) = state.page_content(page).and_then(|c| {
            c.hit(geom(p), tol)
                .filter(|it| it.qr.is_some())
                .map(|it| it.id)
        })
    {
        state.open_qr(id);
    }
    // A double-click on an image opens its image file dialog (GED-044).
    if !running
        && !on_block
        && response.double_clicked()
        && let Some(p) = view.cursor_mm
        && let Some(id) = state.page_content(page).and_then(|c| {
            c.hit(geom(p), tol)
                .filter(|it| it.image.is_some())
                .map(|it| it.id)
        })
    {
        state.open_image(id);
    }
    // A double-click on a dimension shows its properties: the Dimensioning, Lines and
    // Format sections (GED-066, GED-068, GED-069).
    if !running
        && !on_block
        && response.double_clicked()
        && let Some(p) = view.cursor_mm
        && state
            .page_content(page)
            .and_then(|c| c.hit(geom(p), tol).map(|it| it.dim.is_some()))
            .unwrap_or(false)
        && !crate::dock::contains(&state.dock, crate::dock::Tab::Properties)
        && !state
            .flyouts
            .iter()
            .any(|(t, _)| *t == crate::dock::Tab::Properties)
    {
        crate::dock::toggle(&mut state.dock, crate::dock::Tab::Properties);
    }
    // A double-click on a text opens its properties (GED-042).
    if !running
        && !on_block
        && response.double_clicked()
        && let Some(p) = view.cursor_mm
        && let Some(id) = state.page_content(page).and_then(|c| {
            c.hit(geom(p), tol)
                .filter(|it| it.text.is_some())
                .map(|it| it.id)
        })
    {
        // GED-070: in direct editing mode a double-click edits in place.
        state.pending_direct_edit = None;
        // EDT-061: a report entry edits the object it was read from.
        if !state.edit_report_source(id)
            && !(state.settings.bool("user.graphics.direct_editing")
                && state.start_direct_edit(id, None))
        {
            state.open_text(id);
        }
    }
    // A drag on a selected element moves the selection, Ctrl+drag copies it (GED-024);
    // elsewhere on the paper it opens a selection window (GED-023).
    if !running {
        if response.drag_started_by(egui::PointerButton::Primary) {
            view.has_keys = true;
            let from = view.press_mm(ui);
            let hit = from.and_then(|p| {
                state
                    .page_content(page)
                    .and_then(|c| c.hit(geom(p), tol).map(|it| (it.id, it.placed.clone())))
                    .filter(|(id, _)| {
                        state.element_selection.page == Some(page)
                            && state.element_selection.contains(*id)
                    })
            });
            // CAB-056: a route is taken by its path's middle or its unrouted line.
            view.route_from = from
                .filter(|_| !ctrl)
                .and_then(|p| state.route_handle(page, geom(p), tol));
            if view.route_from.is_some() {
            } else if let Some((_, placed)) = hit {
                // A property text of the one selected component moves alone (DEV-040).
                view.move_placed = placed.filter(|_| state.element_selection.ids.len() == 1);
                view.move_from = from;
            } else {
                view.window_from = from;
            }
        }
        if response.drag_stopped_by(egui::PointerButton::Primary) {
            if let (Some(handle), Some(to)) = (view.route_from.take(), view.cursor_mm) {
                result = state.drop_route(page, handle, geom(to), tol);
            }
            let placed = view.move_placed.take();
            if let (Some(from), Some(to)) = (view.move_from.take(), view.cursor_mm) {
                // With snap to grid on, elements on the grid stay on it (GED-018).
                let fine =
                    ui.input(|x| x.modifiers.shift) && !state.selected_view_texts(page).is_empty();
                let snap = |p| {
                    geom(if fine {
                        view.snapped_finely(p)
                    } else {
                        view.snapped(p)
                    })
                };
                let d = snap(to) - snap(from);
                if let Some(placed) = placed {
                    if !d.approx_eq(seized_geom::Point::ORIGIN) {
                        result = state.move_property_text(page, placed.index, d);
                    }
                } else if !d.approx_eq(seized_geom::Point::ORIGIN) {
                    let t = seized_geom::Transform::translate(d);
                    result = if ctrl {
                        state.duplicate(crate::element_edit::Copying::Transformed { page, by: t })
                    } else {
                        state.transform_elements(page, &t, false)
                    };
                }
            }
            if let (Some(from), Some(to)) = (view.window_from.take(), view.cursor_mm) {
                state.select_window(page, geom(from), geom(to), ctrl);
            }
        }
    }
    // DEV-022 multi-connect: pressed and dragged while placing a symbol, the symbol goes
    // to every position on the row where it connects to what lies above or below.
    // CON-027: dragged while placing definition points, one goes on every line crossed.
    if running
        && (state.can_multi_connect()
            || state.drags_definition_points()
            || state.drags_potential_points()
            || state.drags_piping_points()
            || state.drags_net_points())
    {
        if response.drag_started_by(egui::PointerButton::Primary) {
            state.multi_connect = view
                .press_mm(ui)
                .map(|p| state.constrain(view.mouse_point(p)));
        }
        if response.drag_stopped_by(egui::PointerButton::Primary)
            && let (Some(from), Some(to)) = (state.multi_connect.take(), view.cursor_mm)
        {
            let to = state.constrain(view.mouse_point(to));
            result = if state.drags_definition_points() {
                state.place_definition_points_across(page, from, to)
            } else if state.drags_potential_points() {
                state.place_potential_points_across(page, from, to)
            } else if state.drags_piping_points() {
                state.place_piping_points_across(page, from, to)
            } else if state.drags_net_points() {
                state.place_net_points_across(page, from, to)
            } else {
                state.place_multi_connect(page, from, to)
            };
        }
    } else {
        state.multi_connect = None;
    }
    // HPRJ-087: the right button ends a chain of measurements; its menu comes after.
    let ends = response.secondary_clicked() && state.board_links().is_some_and(|l| l.end());
    if running && !ends {
        let i = state.i18n.clone();
        let polyline = matches!(state.tools.active, crate::tools::Tool::Polyline { .. });
        response.context_menu(|ui| {
            if polyline && ui.button(i.tr("Complete polyline")).clicked() {
                result = state.complete_tool();
                ui.close();
            }
            // GED-035: construct from an element clicked next.
            use crate::tools::ConstructionMode;
            for (mode, name) in [
                (ConstructionMode::Perpendicular, "Perpendicular"),
                (ConstructionMode::Tangential, "Tangential"),
            ] {
                if state.can_construct(mode) && ui.button(i.tr(name)).clicked() {
                    state.start_construction(mode);
                    ui.close();
                }
            }
            if ui.button(i.tr("Cancel action")).clicked() {
                state.tools.cancel();
                state.inserting_device = None;
                state.inserting_cable = None;
                ui.close();
            }
        });
    }
    // P3D-052, P3D-057, P3D-058: the commands of a model view on its pop-up menu.
    if !running {
        if response.secondary_clicked()
            && let Some(id) = view
                .cursor_mm
                .and_then(|p| Some(state.page_content(page)?.hit(geom(p), tol)?.id))
            && !state.element_selection.contains(id)
        {
            state.element_selection.page = Some(page);
            state.element_selection.ids = [id].into_iter().collect();
        }
        if state.selected_model_view().is_some() {
            response.context_menu(|ui| crate::model_view_ui::menu(state, ui));
        }
    }
    let free = !ui.ctx().memory(|m| m.focused().is_some())
        && !egui::Popup::is_any_open(ui.ctx())
        && state.dialog.is_none();
    if current && free && (view.has_keys || running) {
        let key = |k| {
            ui.ctx()
                .input_mut(|i| i.consume_key(egui::Modifiers::NONE, k))
        };
        if running && key(egui::Key::Escape) {
            // Esc closes the input box first; the command goes on (GED-013). egui lets go
            // of the box's focus on Esc before this runs, so the box is checked, not focus.
            // An empty box (always shown, GED-052) lets Esc cancel the command.
            match state.input_box.take() {
                Some(b) if !b.text.trim().is_empty() => {}
                _ => {
                    state.tools.cancel();
                    // FUN-027: Esc ends inserting a device, the rest unplaced.
                    state.inserting_device = None;
                    state.inserting_cable = None;
                }
            }
        }
        if running && key(egui::Key::Space) {
            // FUN-027: inserting a device, Space starts the part's next device.
            // FUN-029: placing functions through a macro, it starts over with the first.
            let by_macro = state
                .inserting
                .as_ref()
                .is_some_and(|i| !i.targets.is_empty());
            result = if state.inserting_device.is_some() {
                state.insert_device_again()
            } else if by_macro {
                state.restart_macro_targets();
                Ok(())
            } else {
                state.complete_tool()
            };
        }
        if state.board_links().is_some()
            && key(egui::Key::Delete)
            && let Some(l) = state.board_links()
        {
            l.clear();
        }
        // FUN-027: N passes to the device's next function.
        if running && key(egui::Key::N) {
            if state.inserting_device.is_some() {
                state.next_device_function();
            } else {
                state.next_macro_target();
            }
        }
        // CAB-047: Backspace turns the routing path into a partial one.
        if key(egui::Key::Backspace) {
            state.next_path_kind();
        }
        // FUN-027, CON-022: Backspace opens the Insert device options.
        // PRE-052: placing a symbol otherwise, the symbols of its function category.
        if key(egui::Key::Backspace) {
            if let Some(d) = state.insert_device_options() {
                state.dialog = Some(crate::state::Dialog::PlaceDevice(d));
            } else if let Some(d) = state
                .other_symbols_dialog()
                .or_else(|| state.loop_symbols_dialog())
            {
                state.dialog = Some(crate::state::Dialog::SymbolSelect(d));
            }
        }
        // FUN-027: Shift+Tab gives the device's function in hand the next representation
        // type (before Tab, which it would otherwise also match).
        if state.inserting_device.is_some()
            && ui
                .ctx()
                .input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::Tab))
        {
            result = state.next_representation();
        }
        // GED-089: Tab steps through the variants of what the operational sequence commands
        // place, Shift+Tab through a macro graphic's representation types.
        if matches!(
            state.tools.active,
            crate::tools::Tool::PlaceFunctional { .. }
                | crate::tools::Tool::PlaceGrafcet(_)
                | crate::tools::Tool::PlaceSign { .. }
        ) {
            let tab = |m| ui.ctx().input_mut(|i| i.consume_key(m, egui::Key::Tab));
            let shift = tab(egui::Modifiers::SHIFT);
            if (shift || tab(egui::Modifiers::NONE))
                && let Some(done) = state.sequence_tab(shift)
            {
                result = done;
            }
        }
        // Placing a symbol: Tab turns its connection direction counter-clockwise; Ctrl and
        // moving the mouse steps through its variants (DEV-025).
        let ctrl_move = ui.input(|i| {
            if i.modifiers.command {
                i.pointer.delta().length()
            } else {
                0.0
            }
        });
        // PRE-049: over a piping, Tab steps through the variants that fit it.
        if state.fits_a_line()
            && key(egui::Key::Tab)
            && let Some(p) = view.cursor_mm
        {
            let at = state.constrain(view.mouse_point(p));
            state.align_to_line(page, at, true);
        }
        let doc = state.project.as_ref().map(|p| &p.session.doc);
        if let crate::tools::Tool::PlaceSymbol {
            library,
            number,
            variant,
            ctrl_travel,
            ..
        } = &mut state.tools.active
        {
            if key(egui::Key::Tab) {
                *variant = seized_core::component::turned(*variant);
            }
            *ctrl_travel += ctrl_move;
            const STEP: f32 = 40.0;
            if *ctrl_travel >= STEP {
                *ctrl_travel = 0.0;
                if let Some(s) =
                    doc.and_then(|d| seized_core::component::symbol(d, library, *number))
                {
                    *variant = seized_core::component::next_variant(&s, *variant);
                }
            }
        }
        // PRE-049: over a line of a P&I diagram the symbol takes a variant that fits.
        if let Some(p) = view.cursor_mm {
            let at = state.constrain(view.mouse_point(p));
            state.align_to_line(page, at, false);
        }
        // CON-007, CON-011: connection symbols page their variants the same way.
        state.page_connection_symbol(ctrl_move);
        state.turn_interruption_point(ctrl_move);
        state.turn_bundle_point(ctrl_move);
        state.turn_potential_point(ctrl_move);
        // CON-044: Tab switches the definition point's variant: matching the line, A, B.
        if let crate::tools::Tool::PlaceDefinitionPoint { variant } = &mut state.tools.active
            && key(egui::Key::Tab)
        {
            use seized_core::symbol::VariantName;
            *variant = match variant {
                None => Some(VariantName::A),
                Some(VariantName::A) => Some(VariantName::B),
                Some(_) => None,
            };
        }
        // A symbol's connection point: Tab turns it counter-clockwise (MD-018).
        if let crate::tools::Tool::SymbolPoint { direction } = &mut state.tools.active
            && key(egui::Key::Tab)
        {
            *direction = direction.turned();
        }
        // Highlighting an area: Tab switches to the other corner (GED-023).
        if let crate::tools::Tool::SelectArea { first: Some(a) } = &mut state.tools.active
            && let Some(k) = view.key_cursor
            && key(egui::Key::Tab)
        {
            let other = egui::pos2(a.x as f32, a.y as f32);
            *a = geom(k);
            view.key_cursor = Some(other);
        }
        // MAC-015: Ctrl and circling the cursor cycle the variants of the macro being placed.
        let placing_macro = matches!(state.tools.active, crate::tools::Tool::Place { .. })
            && state
                .inserting
                .as_ref()
                .is_some_and(|i| matches!(i.kind, crate::macro_ui::InsertKind::Macro { .. }));
        if placing_macro && ui.input(|i| i.modifiers.command) {
            if let Some(p) = view.cursor_mm
                && state
                    .circling
                    .get_or_insert_with(Default::default)
                    .step(geom(p))
                && let Err(e) = state.cycle_macro_variant()
            {
                state.status = e;
            }
        } else {
            state.circling = None;
        }
        // Pasting: X keeps the copy level with the original, Y above or below it (GED-024).
        if let crate::tools::Tool::Place { align, .. } = &mut state.tools.active {
            use crate::tools::Align;
            for (k, a) in [
                (egui::Key::X, Align::Horizontal),
                (egui::Key::Y, Align::Vertical),
            ] {
                if key(k) {
                    *align = if *align == a { Align::Free } else { a };
                }
            }
        } else if state.tools.active.reference().is_some() {
            // GED-021: after the first point X and Y switch orthogonal mode on.
            use crate::grid::Ortho;
            for (k, o) in [
                (egui::Key::X, Ortho::Horizontal),
                (egui::Key::Y, Ortho::Vertical),
            ] {
                if key(k) {
                    state.ortho = o;
                }
            }
        }
        // GED-021: < steps horizontal, vertical, off; Shift+< (typed as >) is free
        // orthogonal. Read as typed text: no key code exists for < on every layout.
        let typed: Vec<String> = ui.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Text(t) => Some(t.clone()),
                    _ => None,
                })
                .collect()
        });
        for t in typed {
            match t.as_str() {
                "<" => state.ortho = state.ortho.cycled(),
                ">" => state.ortho = crate::grid::Ortho::Free,
                _ => {}
            }
        }
    }
    if current && free && view.has_keys && !running {
        let take = |m, k| ui.ctx().input_mut(|i| i.consume_key(m, k));
        if take(egui::Modifiers::COMMAND, egui::Key::A) {
            state.select_all_elements(page);
        }
        if take(egui::Modifiers::NONE, egui::Key::Escape) {
            state.element_selection.clear();
        }
        // GED-023 by keyboard: Space highlights an area, Ctrl+Space toggles the element
        // under the keyboard cursor.
        // HPRJ-003: on a harness drawing Space starts its last command again.
        let space = take(egui::Modifiers::NONE, egui::Key::Space);
        if space && state.board_of_page(page).is_some() {
            if let Err(e) = state.repeat_harness_command() {
                state.report_error(e);
            }
        } else if space {
            state.start_tool(crate::tools::Tool::SelectArea { first: None });
        }
        if take(egui::Modifiers::COMMAND, egui::Key::Space)
            && let Some(k) = view.key_cursor.or(view.cursor_mm)
        {
            state.select_at(page, geom(k), tol, true, false);
        }
        // GED-005: Tab steps the keyboard cursor through the selection's element points.
        if take(egui::Modifiers::NONE, egui::Key::Tab)
            && let Some(content) = state.page_content(page)
        {
            let points: Vec<seized_geom::Point> = content
                .items
                .iter()
                .filter(|it| state.element_selection.contains(it.id))
                .flat_map(|it| it.handles())
                .collect();
            if !points.is_empty() {
                let next = view
                    .key_cursor
                    .and_then(|k| points.iter().position(|p| p.distance(geom(k)) < 1e-3))
                    .map_or(0, |at| (at + 1) % points.len());
                let p = points[next];
                view.key_cursor = Some(egui::pos2(p.x as f32, p.y as f32));
            }
        }
    }
    if current && free && view.has_keys {
        keyboard_cursor(state, ui, view, page, step, &mut result);
    }
    if let Err(e) = result {
        state.status = e;
    }
}

/// The keyboard cursor (GED-005): arrows move it by the increment `step` from where it is
/// (the view scrolls along at its edge), Shift+arrows scroll, Home/End and Ctrl+Home/End go
/// to the edges of the view, Alt+Home to the nearest element point, Enter picks the point.
fn keyboard_cursor(
    state: &mut AppState,
    ui: &egui::Ui,
    view: &mut crate::canvas::CanvasView,
    page: ObjectId,
    step: egui::Vec2,
    result: &mut Result<(), String>,
) {
    use egui::{Key, Modifiers};
    let take = |m: Modifiers, k: Key| ui.ctx().input_mut(|i| i.consume_key(m, k));
    let visible = view.visible_mm();
    // It starts where the mouse is, on the grid while snap is on (GED-016: the increment
    // applies from the current cursor position).
    let at = view
        .key_cursor
        .unwrap_or_else(|| view.snapped(view.cursor_mm.unwrap_or_else(|| visible.center())));
    // egui ignores extra Shift and Alt when matching keys, so the most specific
    // combinations are taken first.
    //
    // GED-005: Shift+Alt+arrow jumps to the next element point in that direction at the
    // same height (or above/below); Shift+Ctrl+arrow to the next crossing of the lines
    // through all element points; Shift+arrow scrolls; an arrow moves by the increment.
    let arrows = [
        (Key::ArrowRight, egui::vec2(1.0, 0.0)),
        (Key::ArrowLeft, egui::vec2(-1.0, 0.0)),
        (Key::ArrowUp, egui::vec2(0.0, 1.0)),
        (Key::ArrowDown, egui::vec2(0.0, -1.0)),
    ];
    // Alt+arrow and Ctrl+arrow do the same with the insertion points of symbols.
    for (k, dir) in arrows {
        let jump = if take(Modifiers::SHIFT | Modifiers::ALT, k) {
            Some((true, false))
        } else if take(Modifiers::SHIFT | Modifiers::COMMAND, k) {
            Some((false, false))
        } else if take(Modifiers::ALT, k) {
            Some((true, true))
        } else if take(Modifiers::COMMAND, k) {
            Some((false, true))
        } else {
            None
        };
        if let Some((same_line, insertion)) = jump {
            let points: Vec<seized_geom::Point> = if insertion {
                state
                    .session()
                    .map(|s| {
                        s.doc
                            .children(page)
                            .filter_map(seized_core::component::insertion_point_of_component)
                            .collect()
                    })
                    .unwrap_or_default()
            } else {
                state
                    .page_content(page)
                    .map(|c| c.items.iter().flat_map(|it| it.handles()).collect())
                    .unwrap_or_default()
            };
            if let Some(to) = jump_target(&points, geom(at), dir, same_line) {
                let to = egui::pos2(to.x as f32, to.y as f32);
                view.key_cursor = Some(to);
                view.scroll_to(to, step);
            }
            continue;
        }
        let d = dir * step;
        if take(Modifiers::SHIFT, k) {
            view.pan += egui::vec2(-d.x, d.y) * view.zoom;
        } else if take(Modifiers::NONE, k) {
            let to = at + d;
            view.key_cursor = Some(to);
            view.scroll_to(to, step);
        }
    }
    // Alt+Home: the nearest element point, wherever the grid is.
    if take(Modifiers::ALT, Key::Home)
        && let Some(content) = state.page_content(page)
    {
        let here = geom(at);
        let nearest = content
            .items
            .iter()
            .flat_map(|it| it.handles())
            .min_by(|a, b| a.distance(here).total_cmp(&b.distance(here)));
        if let Some(p) = nearest {
            view.key_cursor = Some(egui::pos2(p.x as f32, p.y as f32));
        }
    }
    let edges = [
        (
            Modifiers::COMMAND,
            Key::Home,
            egui::pos2(at.x, visible.max.y),
        ),
        (
            Modifiers::COMMAND,
            Key::End,
            egui::pos2(at.x, visible.min.y),
        ),
        (Modifiers::NONE, Key::Home, egui::pos2(visible.min.x, at.y)),
        (Modifiers::NONE, Key::End, egui::pos2(visible.max.x, at.y)),
    ];
    for (m, k, to) in edges {
        if take(m, k) {
            view.key_cursor = Some(view.snapped(to));
        }
    }
    if take(Modifiers::NONE, Key::Enter) {
        let p = view.key_cursor.unwrap_or(at);
        view.key_cursor = Some(p);
        if state.tools.active.is_running() {
            let tol = view.tolerance_mm();
            *result = state.pick_with(page, geom(p), tol, false);
        } else {
            edit_point(state, page, geom(p));
        }
    }
}

/// The next point from `at` in direction `dir` (a unit axis vector) among `points`: with
/// `same_line` the element points at the same height (or position), otherwise the crossings
/// of the horizontal and vertical lines through all of them on the cursor's line (GED-005).
fn jump_target(
    points: &[seized_geom::Point],
    at: seized_geom::Point,
    dir: egui::Vec2,
    same_line: bool,
) -> Option<seized_geom::Point> {
    // The keyboard cursor is kept in f32: compare to a thousandth of a millimetre.
    const EPS: f64 = 1e-3;
    let horizontal = dir.x != 0.0;
    let sign = f64::from(dir.x + dir.y);
    let ahead = |p: seized_geom::Point| {
        let d = if horizontal { p.x - at.x } else { p.y - at.y };
        (sign * d > EPS).then_some(sign * d)
    };
    let candidates = points.iter().filter_map(|p| {
        if same_line {
            let off = if horizontal { p.y - at.y } else { p.x - at.x };
            (off.abs() < EPS).then_some(*p)
        } else if horizontal {
            Some(seized_geom::pt(p.x, at.y))
        } else {
            Some(seized_geom::pt(at.x, p.y))
        }
    });
    candidates
        .filter_map(|p| ahead(p).map(|d| (d, p)))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, p)| p)
}

/// Grid units with up to two decimals, without trailing zeros.
fn fmt_grid(v: f64) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

/// Enter on an element point of the selection starts editing that point (GED-005): it
/// follows the cursor until the next pick, stretching the elements that have it. Enter on a
/// polyline segment's midpoint inserts a corner there instead.
fn edit_point(state: &mut AppState, page: ObjectId, p: seized_geom::Point) {
    // On a selected polyline's segment midpoint: a new corner there (GED-033).
    let corner = state.element_selection.ids.iter().find_map(|id| {
        let o = state.session()?.doc.get(*id)?;
        let shape = seized_core::graphics::shape_of(o)?;
        // The segments' midpoints, on the arc of an arc segment.
        matches!(shape, seized_geom::Shape::Polyline { .. })
            .then(|| shape.midpoints())?
            .into_iter()
            .position(|m| m.distance(p) < 1e-3)
            .map(|k| (*id, k + 1))
    });
    if let Some((element, index)) = corner {
        state.start_tool(crate::tools::Tool::InsertCorner {
            element,
            index,
            at: p,
        });
        state.tools.page = Some(page);
        return;
    }
    let on_point = state.page_content(page).is_some_and(|c| {
        c.items
            .iter()
            .filter(|it| state.element_selection.contains(it.id))
            .flat_map(|it| it.handles())
            .any(|q| q.distance(p) < 1e-3)
    });
    if !on_point {
        return;
    }
    let window = seized_geom::Rect::from_corners(p, p).expand(1e-3);
    state.start_tool(crate::tools::Tool::Stretch {
        corner: Some(p),
        window: Some(window),
        base: Some(p),
    });
    state.tools.page = Some(page);
}

/// What the editor status bar asks for that changes the page or the settings.
#[derive(Default)]
struct StatusRequest {
    /// A grid size picked from the grid menu.
    grid: Option<f64>,
    /// A grid size to keep in the user's list (GED-018).
    store_grid: Option<f64>,
    /// The input box switch (GED-052: the same as the setting).
    toggle_input_box: bool,
    /// The design mode switch (GED-020).
    toggle_design_mode: bool,
    toggle_quick_snap: bool,
}

/// Editor status bar (UI-013): each item is an indicator and, where it makes sense, the
/// command that changes it.
fn editor_status_bar(
    state: &AppState,
    ui: &mut egui::Ui,
    view: &mut crate::canvas::CanvasView,
    facts: &PageFacts,
    hint: Option<String>,
) -> StatusRequest {
    let i = state.i18n.clone();
    let on_off = |b: bool| if b { i.tr("On") } else { i.tr("Off") };
    let mut asked = StatusRequest::default();
    // Wrapped: with a command's prompt the items no longer fit one row on narrower windows.
    ui.horizontal_wrapped(|ui| {
        // The running command and what it asks for next.
        let tool = &state.tools.active;
        if tool.is_running() {
            ui.label(egui::RichText::new(i.tr(tool.label())).strong());
            ui.label(i.tr(state.tools.prompt()));
            if let Some(h) = hint {
                ui.strong(h);
            }
            ui.separator();
        }
        // GED-003: the page's coordinate system, or the other one while switched.
        let coords = seized_core::coords::PageCoords {
            system: view.coord_override.unwrap_or(facts.coords.system),
            ..facts.coords
        };
        let (ax, ay) = coords.axes();
        let cursor = match view.cursor_mm {
            Some(p) => {
                let d = coords.to_display(geom(p));
                if coords.system.is_logical() {
                    format!("{ax} {}  {ay} {}", fmt_grid(d.x), fmt_grid(d.y))
                } else {
                    format!(
                        "{ax} {}  {ay} {}",
                        state.fmt_length(d.x),
                        state.fmt_length(d.y)
                    )
                }
            }
            None => format!("{ax} –  {ay} –"),
        };
        if ui
            .add(egui::Button::new(cursor).frame(false))
            .on_hover_text(
                i.tr("Cursor position; click to switch between millimetres and grid units"),
            )
            .clicked()
        {
            view.coord_override = match view.coord_override {
                Some(_) => None,
                None => Some(facts.coords.system.switched()),
            };
        }
        ui.separator();
        let snap = format!("{}: {}", i.tr("Object snap"), on_off(view.snap_objects));
        if ui.add(egui::Button::new(snap).frame(false)).clicked() {
            view.snap_objects = !view.snap_objects;
        }
        ui.separator();
        let snap = format!("{}: {}", i.tr("Snap to grid"), on_off(view.snap_grid));
        if ui.add(egui::Button::new(snap).frame(false)).clicked() {
            view.snap_grid = !view.snap_grid;
        }
        ui.separator();
        // GED-018: the page's grid, the user's stored sizes, and grid display.
        let grid = format!(
            "{} {} ({})",
            i.tr("Grid"),
            state.fmt_length(f64::from(view.grid_mm)),
            on_off(view.show_grid)
        );
        ui.menu_button(grid, |ui| {
            let sizes = crate::grid::grid_sizes(&state.settings, crate::grid::SIZES_SETTING);
            for &g in &sizes {
                let current = (g - f64::from(view.grid_mm)).abs() < 1e-6;
                if ui.selectable_label(current, state.fmt_length(g)).clicked() {
                    asked.grid = Some(g);
                    ui.close();
                }
            }
            ui.separator();
            // Any other size is typed; Enter gives it to the page.
            let current = f64::from(view.grid_mm);
            let mut typed = current;
            ui.horizontal(|ui| {
                ui.label(i.tr("Grid size"));
                ui.add(
                    egui::DragValue::new(&mut typed)
                        .speed(0.0)
                        .range(0.01..=1000.0)
                        .max_decimals(3)
                        .suffix(" mm")
                        .update_while_editing(false),
                );
            });
            if (typed - current).abs() > 1e-6 {
                asked.grid = Some(typed);
            }
            let stored = sizes.iter().any(|g| (g - current).abs() < 1e-6);
            if ui
                .add_enabled(
                    !stored && sizes.len() < crate::grid::MAX_GRID_SIZES,
                    egui::Button::new(i.tr("Store this grid size")),
                )
                .on_disabled_hover_text(
                    i.tr("Up to five sizes are kept: change them in the settings"),
                )
                .clicked()
            {
                asked.store_grid = Some(current);
            }
            ui.separator();
            ui.checkbox(&mut view.show_grid, i.tr("Show grid"));
        })
        .response
        .on_hover_text(i.tr("Grid size of the page, and grid display"));
        ui.separator();
        let input = format!(
            "{}: {}",
            i.tr("Input box"),
            on_off(state.settings.bool("user.graphics.input_box_2d"))
        );
        if ui
            .add(egui::Button::new(input).frame(false))
            .on_hover_text(i.tr("Show the input box whenever a command runs"))
            .clicked()
        {
            asked.toggle_input_box = true;
        }
        ui.separator();
        // GED-070: the direct editing mode's indicator.
        if state.settings.bool("user.graphics.direct_editing") {
            ui.label(egui::RichText::new(i.tr("Direct editing")).strong());
            ui.separator();
        }
        let design = format!("{}: {}", i.tr("Design mode"), on_off(state.design_mode));
        if ui
            .add(egui::Button::new(design).frame(false))
            .on_hover_text(i.tr(
                "Edit commands start by picking the element, then a reference and a target point",
            ))
            .clicked()
        {
            asked.toggle_design_mode = true;
        }
        let quick = format!("{}: {}", i.tr("Quick snap"), on_off(state.quick_snap));
        if ui
            .add(egui::Button::new(quick).frame(false))
            .on_hover_text(i.tr(
                "Hold Q: placed symbols snap onto connection lines, insertion points snap strongly",
            ))
            .clicked()
        {
            asked.toggle_quick_snap = true;
        }
        if let Some(o) = state.ortho.label() {
            ui.separator();
            ui.label(egui::RichText::new(i.tr(o)).strong());
        }
        ui.separator();
        // UI-013: while a text is entered, the language it is entered in.
        let kind = i.tr(if facts.logic { "Logic" } else { "Graphic" });
        let kind = match &state.direct_edit {
            Some(_) => format!("{kind} [{}]", state.lang),
            None => kind.to_string(),
        };
        ui.label(kind).on_hover_text(i.tr("Page report type"));
        ui.separator();
        ui.label(format!("1:{}", trim_number(facts.scale)))
            .on_hover_text(i.tr("Page scale"));
        ui.separator();
        let zoom = format!("{} {:.0}%", i.tr("Zoom"), view.zoom / 2.0 * 100.0);
        if ui
            .add(egui::Button::new(zoom).frame(false))
            .on_hover_text(i.tr("Click to show the entire page"))
            .clicked()
        {
            view.request_fit();
        }
    });
    asked
}

/// `2` for 2.0, `2.5` for 2.5.
fn trim_number(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Thumbnails of the selected pages; double-click opens one (PAGE-016).
fn preview(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    if state
        .preview_macro
        .as_ref()
        .is_some_and(|(_, pages)| *pages != state.selection())
    {
        state.preview_macro = None;
    }
    if let Some((file, _)) = state.preview_macro.clone() {
        crate::macro_ui::variant_tiles(state, ui, &file);
        return;
    }
    // UI-040: the parts selected in the parts editor show their images and macros.
    if !state.part_preview.is_empty() {
        let ids = state.part_preview.clone();
        // While parts management is open its selection is what is shown.
        if state.parts_editor.is_some() {
            state.in_parts_management(|s| crate::parts_editor::part_tiles(s, ui, &i, &ids));
        } else {
            crate::parts_editor::part_tiles(state, ui, &i, &ids);
        }
        return;
    }
    // FUN-018: objects selected in a navigator show their pages, with where they are
    // marked; otherwise the selected pages.
    let devices = state.object_preview();
    let marks: std::collections::HashMap<ObjectId, Vec<seized_geom::Point>> =
        devices.iter().cloned().collect();
    let pages = if state.preview_ids.is_empty() {
        state.selection()
    } else {
        devices.into_iter().map(|(p, _)| p).collect()
    };
    if pages.is_empty() {
        ui.weak(i.tr("Select pages to preview them."));
        return;
    }
    // UI-040: tile width from the user interface settings.
    let tile = state.settings.int("user.gui.preview_tile_width") as f32;
    let mut open = None;
    egui::ScrollArea::vertical()
        .id_salt("preview")
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for id in pages {
                    let Some(PageFacts { title, .. }) = page_facts(state, id) else {
                        continue;
                    };
                    ui.vertical(|ui| {
                        ui.set_width(tile);
                        let (rect, resp) = ui.allocate_exact_size(
                            egui::vec2(tile, tile * 0.71),
                            egui::Sense::click(),
                        );
                        thumbnail(ui, rect);
                        if let Some(points) = marks.get(&id) {
                            mark(ui, rect, state, id, points);
                        }
                        let resp = resp.on_hover_text(title.clone());
                        if resp.double_clicked() {
                            open = Some(id);
                        }
                        ui.label(egui::RichText::new(title).small());
                    });
                }
            });
        });
    if let Some(id) = open {
        state.open_page(id);
    }
}

/// Marks `points` (mm on page `page`) on its thumbnail `rect` (FUN-018).
fn mark(
    ui: &egui::Ui,
    rect: egui::Rect,
    state: &AppState,
    page: ObjectId,
    points: &[seized_geom::Point],
) {
    let Some(s) = state.session() else {
        return;
    };
    let Some(o) = s.doc.get(page) else {
        return;
    };
    let (w, h) = seized_core::plot_frame::of(&s.doc, o).size_mm;
    let painter = ui.painter_at(rect);
    for p in points {
        let at = egui::pos2(
            rect.left() + rect.width() * (p.x / w) as f32,
            rect.bottom() - rect.height() * (p.y / h) as f32,
        );
        painter.circle_stroke(at, 4.0, egui::Stroke::new(2.0, ui.visuals().warn_fg_color));
    }
}

/// Paints a miniature sheet with its frame (page content comes with the graphical editor).
pub(crate) fn thumbnail(ui: &egui::Ui, rect: egui::Rect) {
    let v = ui.visuals();
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 2.0, v.extreme_bg_color);
    let frame = &seized_core::plot_frame::built_in()[0];
    let inner =
        rect.shrink(rect.width() * (seized_core::coords::FRAME_MARGIN_MM / frame.size_mm.0) as f32);
    painter.rect_stroke(
        inner,
        0.0,
        egui::Stroke::new(1.0, v.text_color()),
        egui::StrokeKind::Inside,
    );
}

/// Keeps per-page canvas views when the current page changes.
pub fn sync_canvas(state: &mut AppState) {
    if state.canvas_owner == state.selected_page {
        return;
    }
    let show_grid = state.canvas.show_grid;
    if let Some(old) = state.canvas_owner {
        let view = std::mem::take(&mut state.canvas);
        // A change of page is a step in the view history (GED-007).
        if state.selected_page.is_some() {
            state.views.record(crate::view_history::View {
                page: old,
                zoom: view.zoom,
                pan: view.pan,
            });
        }
        state.canvases.insert(old, view);
    }
    state.canvas = state
        .selected_page
        .and_then(|id| state.canvases.remove(&id))
        .unwrap_or_default();
    state.canvas.show_grid = show_grid;
    state.canvas_owner = state.selected_page;
}
