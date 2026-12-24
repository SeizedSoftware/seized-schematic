//! The nailboard environment in the desktop (T10.61; spec HDOC-002, HDOC-004, HDOC-037,
//! HDOC-041, HDOC-048, HDOC-050): the Nailboard window beside the open nailboard's page with
//! its General info, layers and the sections of its other files, and what its commands do.

use std::collections::BTreeSet;

use eframe::egui;
use seized_core::harness_board as hb;
use seized_core::harness_board_dims as bd;
use seized_core::harness_board_layers::{self as bl, ElementType};
use seized_core::harness_board_tables as btab;
use seized_core::harness_display as dc;
use seized_core::harness_doc as hd;
use seized_core::harness_nailboard as nb;
use seized_core::harness_project as hpj;
use seized_core::harness_spot::Spot;
use seized_core::object::ObjectId;

use crate::harness_library_ui::Ask;
use crate::state::AppState;

/// A harness drawing's own grid (HDOC-010, HPRJ-004).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoardGrid {
    pub shown: bool,
    /// The mouse is drawn to it.
    pub snaps: bool,
}

impl AppState {
    pub(crate) fn board_page(&self, board: ObjectId) -> Result<ObjectId, String> {
        self.project_doc()?
            .get(board)
            .and_then(|o| ObjectId::parse(o.text(nb::PAGE_KEY)))
            .ok_or_else(|| "The nailboard has no page".into())
    }

    /// The global grid of harness drawing page `page` (HDOC-010); none on other pages, whose
    /// grid is the editor's.
    pub(crate) fn board_grid(&self, page: ObjectId) -> Option<BoardGrid> {
        let board = self.board_of_page(page)?;
        let o = self.project_doc().ok()?.get(board)?;
        Some(BoardGrid {
            shown: bl::global_grid(o),
            snaps: bl::global_snap(o),
        })
    }

    /// Switches of the global grid of `page`, by property, in one step.
    pub(crate) fn set_board_grid(
        &mut self,
        page: ObjectId,
        switches: &[(&str, bool)],
    ) -> Result<(), String> {
        let board = self.board_of_page(page).ok_or("No harness drawing")?;
        let changes = switches
            .iter()
            .map(|(key, on)| {
                let value = seized_core::value::Value::Bool(*on);
                seized_core::command::Change::set(board, key, value)
            })
            .collect();
        self.harness_project_commit("Global grid", changes)
    }

    /// The General info (HDOC-002) of 2D document `board`: `key` set to `text`.
    pub fn set_board_info(&mut self, board: ObjectId, key: &str, text: &str) -> Result<(), String> {
        let changes = vec![seized_core::command::Change::set(
            board,
            key,
            seized_core::value::Value::Text(text.trim().into()),
        )];
        self.harness_project_commit("General info", changes)
    }

    /// A tree quick action or context command (HDOC-004, HDOC-037): `elements` given state
    /// `key` `on`.
    pub fn set_board_state(
        &mut self,
        elements: &[ObjectId],
        key: &str,
        on: bool,
    ) -> Result<(), String> {
        let changes = hb::set_state(self.project_doc()?, elements, key, on);
        if changes.is_empty() {
            return Ok(());
        }
        // An unselectable element leaves the selection; a hidden one stays, as in a 3D
        // document, so that Show finds it.
        if on && key == hd::UNSELECTABLE_KEY {
            self.element_selection.ids.retain(|e| !elements.contains(e));
        }
        self.harness_project_commit(if on { "Hide" } else { "Show" }, changes)
    }

    /// Hide all but selected (HDOC-037) on nailboard `board`'s page.
    pub fn board_hide_all_but_selected(&mut self, board: ObjectId) -> Result<(), String> {
        let page = self.board_page(board)?;
        let keep: BTreeSet<ObjectId> = self.element_selection.ids.iter().copied().collect();
        let changes = hb::hide_all_but(self.project_doc()?, page, &keep);
        self.harness_project_commit("Hide all but selected", changes)
    }

    /// Show all, or Remove all permanent highlights (HDOC-037).
    pub fn board_clear_state(&mut self, board: ObjectId, key: &str) -> Result<(), String> {
        let page = self.board_page(board)?;
        let changes = hb::clear_state(self.project_doc()?, page, key);
        self.harness_project_commit("Show", changes)
    }

    /// Selects `elements` on nailboard `board`'s page.
    pub fn select_board_elements(
        &mut self,
        board: ObjectId,
        elements: &[ObjectId],
    ) -> Result<(), String> {
        let page = self.board_page(board)?;
        let doc = self.project_doc()?;
        let pickable: Vec<ObjectId> = elements
            .iter()
            .copied()
            .filter(|e| {
                doc.get(*e)
                    // A hidden element can be chosen in the tree, to be shown again.
                    .is_some_and(hd::selectable)
            })
            .collect();
        self.element_selection.page = Some(page);
        self.element_selection.ids = pickable.into_iter().collect();
        Ok(())
    }

    /// Zoom to (HDOC-004, HDOC-048): the page's view fits `elements`.
    pub fn zoom_to_board_elements(
        &mut self,
        board: ObjectId,
        elements: &[ObjectId],
    ) -> Result<(), String> {
        let page = self.board_page(board)?;
        let doc = self.project_doc()?;
        let r = elements
            .iter()
            .filter_map(|e| doc.get(*e))
            .filter_map(seized_core::graphics::shape_of)
            .map(seized_geom::Shape::bounds)
            .reduce(seized_geom::Rect::union)
            .ok_or("Nothing to zoom to")?
            .expand(10.0);
        self.zoom_request = Some((page, r.min, r.max));
        Ok(())
    }

    /// A layer command of 2D document `board` (HDOC-006), committed as one step.
    pub fn board_layers(
        &mut self,
        label: &str,
        f: impl FnOnce(
            &seized_core::object::Document,
        ) -> Result<Vec<seized_core::command::Change>, String>,
    ) -> Result<(), String> {
        let changes = f(self.project_doc()?)?;
        self.harness_project_commit(label, changes)
    }

    /// Manual assignment (HDOC-006): the selected elements onto layer `l`.
    pub fn assign_board_layer(&mut self, l: ObjectId) -> Result<(), String> {
        let changes = self
            .element_selection
            .ids
            .iter()
            .map(|e| {
                seized_core::command::Change::set(
                    *e,
                    bl::ELEMENT_KEY,
                    seized_core::value::Value::Text(l.to_string()),
                )
            })
            .collect();
        self.harness_project_commit("Layer", changes)
    }

    /// A bound-object command of nailboard `board` (HDOC-024, HDOC-029, HDOC-030, HDOC-040)
    /// on its page, committed as one step.
    pub fn board_bound(
        &mut self,
        board: ObjectId,
        label: &str,
        f: impl FnOnce(
            &seized_core::object::Document,
            ObjectId,
        ) -> Result<Vec<seized_core::command::Change>, String>,
    ) -> Result<(), String> {
        let page = self.board_page(board)?;
        let changes = f(self.project_doc()?, page)?;
        self.harness_project_commit(label, changes)
    }

    /// Hangs the 2D drawing of library part `number` (`variant`) on the cursor, over the page
    /// of `board` (HPRT-038, HDOC-029), beside a control point it follows when `bind`: the
    /// part is stored in the project first.
    pub(crate) fn start_placing_drawing(
        &mut self,
        board: ObjectId,
        number: &str,
        variant: &str,
        bind: bool,
    ) -> Result<(), String> {
        self.board_page(board)?;
        let part = self.bring_harness_item(&(number.to_string(), variant.to_string()))?;
        self.start_board_tool(crate::harness_board_tools::BoardTool::PartSymbol {
            part,
            bind,
            on: None,
        })
    }

    /// Inner or outer dimension (HDOC-032) of nailboard `board` between control points `a`
    /// and `b`.
    pub fn board_dimension(
        &mut self,
        board: ObjectId,
        a: Spot,
        b: Spot,
        inner: bool,
        offset: f64,
    ) -> Result<(), String> {
        let doc = self.project_doc()?;
        let o = doc.get(board).ok_or("The nailboard is gone")?;
        let changes = bd::dimension(doc, o, a, b, inner, offset, &self.settings)?;
        self.harness_project_commit(
            if inner {
                "Inner dimension"
            } else {
                "Outer dimension"
            },
            changes,
        )
    }

    /// A table or balloon command (HDOC-023, HDOC-025, HDOC-026) of nailboard `board`.
    pub fn board_tables(
        &mut self,
        board: ObjectId,
        label: &str,
        f: impl FnOnce(
            &seized_core::object::Document,
            &seized_core::object::Object,
        ) -> Result<Vec<seized_core::command::Change>, String>,
    ) -> Result<(), String> {
        let doc = self.project_doc()?;
        let changes = f(doc, doc.get(board).ok_or("The nailboard is gone")?)?;
        self.harness_project_commit(label, changes)
    }

    /// The board tables of `board` with a selected element; all of `kind` when none is.
    pub fn chosen_board_tables(&self, board: ObjectId, kind: btab::Kind) -> Vec<ObjectId> {
        let (Ok(page), Ok(doc)) = (self.board_page(board), self.project_doc()) else {
            return Vec::new();
        };
        let of_kind: Vec<ObjectId> = btab::tables(doc, page)
            .into_iter()
            .filter(|g| btab::Kind::of(g.text(btab::KIND_KEY)) == Some(kind))
            .map(|g| g.id)
            .collect();
        let selected: Vec<ObjectId> = of_kind
            .iter()
            .copied()
            .filter(|g| {
                seized_core::groups::members(doc, *g)
                    .iter()
                    .any(|m| self.element_selection.ids.contains(m))
            })
            .collect();
        if selected.is_empty() {
            of_kind
        } else {
            selected
        }
    }

    /// The placements whose derived elements are selected on `board`'s page.
    pub fn selected_board_placements(&self) -> Vec<ObjectId> {
        let Ok(doc) = self.project_doc() else {
            return Vec::new();
        };
        let mut out: Vec<ObjectId> = self
            .element_selection
            .ids
            .iter()
            .filter_map(|e| doc.get(*e))
            .filter_map(hb::source_of)
            .filter(|s| doc.get(*s).is_some_and(|o| o.class == hd::PLACEMENT_CLASS))
            .collect();
        out.sort();
        out.dedup();
        out
    }

    /// Save as template (HDOC-009): nailboard `board`'s template written to `path`.
    pub fn save_board_template(
        &self,
        board: ObjectId,
        path: &std::path::Path,
    ) -> Result<(), String> {
        let doc = self.project_doc()?;
        let o = doc.get(board).ok_or("The nailboard is gone")?;
        let t = seized_core::harness_board_template::save(doc, o)?;
        std::fs::write(path, seized_core::harness_board_template::to_file(&t))
            .map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Apply template (HDOC-009): the template at `path` on nailboard `board`, its tables
    /// filled from the board's harnesses.
    pub fn apply_board_template(
        &mut self,
        board: ObjectId,
        path: &std::path::Path,
    ) -> Result<(), String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let t = seized_core::harness_board_template::from_file(&text)?;
        self.fill_from_template(board, &t)
    }

    /// Template `t` applied to `board`.
    pub fn fill_from_template(
        &mut self,
        board: ObjectId,
        t: &seized_core::harness_board_template::Template,
    ) -> Result<(), String> {
        let read = |f: &str| std::fs::read_to_string(f).ok();
        // Drawn again: the template may bring another display configuration.
        self.board_step(board, "Apply template", |d, n| {
            seized_core::harness_board_template::apply(d, n, t, &read)
        })
    }

    /// A display configuration command (HDOC-011) on the project's sets.
    pub fn display_sets(
        &mut self,
        label: &str,
        f: impl FnOnce(
            &seized_core::object::Document,
        ) -> Result<Vec<seized_core::command::Change>, String>,
    ) -> Result<(), String> {
        let changes = f(self.project_doc()?)?;
        self.harness_project_commit(label, changes)
    }

    /// Apply display configuration (HDOC-018): `board` takes set `name` and is drawn again.
    pub fn apply_display_set(&mut self, board: ObjectId, name: &str) -> Result<(), String> {
        self.board_step(board, "Apply display configuration", |d, _| {
            dc::apply(d, board, name).map(|c| vec![c])
        })
    }

    /// Avoid display configuration (HDOC-018) on the selected elements.
    pub fn set_avoid_display(&mut self, on: bool) -> Result<(), String> {
        let ids: Vec<ObjectId> = self.element_selection.ids.iter().copied().collect();
        let changes = hb::set_state(self.project_doc()?, &ids, dc::AVOID_KEY, on);
        self.harness_project_commit("Avoid display configuration", changes)
    }

    /// Go to source (HDOC-041): the source object selected in its open 3D document, zoomed to.
    pub fn board_go_to_source(&mut self, source: ObjectId) -> Result<(), String> {
        let (document, object) = hb::source_target(self.project_doc()?, source)
            .ok_or("The source is not in a workspace or workdesk")?;
        self.open_harness_document(document)?;
        self.selection3d = vec![object];
        self.zoom_to_harness(&[object])
    }
}

/// The windows of the drawing whose page is in front (HDOC-001).
pub fn windows(state: &mut AppState, ctx: &egui::Context) {
    follow_page(state);
    crate::harness_nailboard_ui::sources_panel(state, ctx);
    crate::harness_board_compare_ui::wizard(state, ctx);
    window(state, ctx);
}

/// Another page in front brings its own drawing's windows, or none. Only a change of page
/// does so: a window closed on the page stays closed.
fn follow_page(state: &mut AppState) {
    let page = state
        .selected_page
        .filter(|p| state.open_pages().contains(p));
    if page == state.board_page {
        return;
    }
    state.board_page = page;
    let drawing = page.and_then(|p| nb::of_page(state.project_doc().ok()?, p));
    if page.is_some() {
        state.harness_nailboard = drawing;
    }
}

/// The Nailboard window of the open nailboard.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(board) = state.harness_nailboard else {
        return;
    };
    // HDOC-039: the comparison's view, kept between frames.
    let mut compare = match state.board_compare.remove(&board) {
        Some(v) => v,
        None => match state.project_doc() {
            Ok(doc) => crate::harness_board_compare_ui::CompareView::new(doc, board),
            Err(_) => return,
        },
    };
    let mut styles = std::mem::take(&mut state.board_styles);
    let Ok(doc) = state.project_doc() else { return };
    let Some(o) = doc.get(board) else { return };
    let i = state.i18n.clone();
    let fmt = state.display_format();
    let bg =
        seized_core::color::Background::from_key(&state.settings.text("user.graphics.background"));
    let mut asks: Vec<Ask> = Vec::new();
    let mut opts = state.board_options.clone();
    let mut tree = state.board_tree.clone();
    let mut props = state.board_props.clone();
    let mut views = state.board_views.clone();
    let mut print = state.board_print.clone();
    let selected = state.element_selection.ids.clone();
    let mut open = true;
    let kind = if nb::is_cable_drawing(o) {
        "Cable drawing"
    } else {
        "Nailboard"
    };
    egui::Window::new(format!("{} – {}", i.tr(kind), o.text(hpj::NAME_KEY)))
        .id(egui::Id::unique("harness_board_window"))
        .open(&mut open)
        .default_width(320.0)
        // Its sections opened together are taller than any screen.
        .default_height(ctx.content_rect().height() * 0.8)
        .vscroll(true)
        .show(ctx, |ui| {
            // HLIB-073: the plug-ins that target this kind of document.
            let module = if nb::is_cable_drawing(o) {
                "cable_drawing"
            } else {
                "nailboard"
            };
            if let Some(item) = crate::plugins::items_menu(ui, &i, &state.plugin_menu(module)) {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.run_extension(&item.action);
                    Ok(())
                }));
            }
            if state.board_sources.closed && ui.button(i.tr("Drawing source…")).clicked() {
                asks.push(Box::new(|s: &mut AppState| {
                    s.board_sources.closed = false;
                    Ok(())
                }));
            }
            general_info(ui, &i, &fmt, o, true, &mut asks);
            // HDOC-014: a cable drawing's dimensions with or without the connectors.
            if nb::is_cable_drawing(o) {
                let mut with = seized_core::harness_cable_drawing::with_connectors(o);
                if ui
                    .checkbox(&mut with, i.tr("Dimensions with connectors"))
                    .changed()
                {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.board_step(board, "Connector mode", |_, _| {
                            Ok(vec![seized_core::command::Change::set(
                                board,
                                seized_core::harness_cable_drawing::MODE_KEY,
                                seized_core::value::Value::Text(
                                    if with { "with" } else { "without" }.into(),
                                ),
                            )])
                        })
                    }));
                }
            }
            egui::CollapsingHeader::new(i.tr("Properties"))
                .id_salt("harness_board_properties")
                .default_open(true)
                .show(ui, |ui| {
                    crate::harness_board_props_ui::section(
                        ui,
                        state,
                        doc,
                        o,
                        &mut props,
                        &mut styles,
                        &mut asks,
                    );
                });
            egui::CollapsingHeader::new(i.tr("Views"))
                .id_salt("harness_board_views")
                .show(ui, |ui| {
                    crate::harness_board_views_ui::section(
                        ui, doc, &i, board, &mut views, &mut asks,
                    );
                });
            egui::CollapsingHeader::new(i.tr("Highlight colours"))
                .id_salt("harness_board_highlight_colors")
                .show(ui, |ui| {
                    crate::harness_board_views_ui::colors(ui, doc, &i, &mut views, &mut asks);
                });
            layers_section(ui, doc, &i, board, !selected.is_empty(), &mut asks);
            crate::harness_board_objects_ui::sections(ui, state, doc, o, bg, &mut opts, &mut asks);
            crate::harness_table_ui::section(ui, (doc, &state.settings), o, &i, bg, &mut asks);
            egui::CollapsingHeader::new(i.tr("Borders and headers"))
                .id_salt("harness_board_sheet")
                .show(ui, |ui| {
                    crate::harness_board_sheet_ui::section(ui, state, doc, o, &mut asks);
                });
            egui::CollapsingHeader::new(i.tr("Drawing template"))
                .id_salt("harness_board_template")
                .show(ui, |ui| {
                    crate::harness_board_sheet_ui::template(ui, &i, o, &mut asks);
                });
            egui::CollapsingHeader::new(i.tr("Print frames"))
                .id_salt("harness_board_print")
                .show(ui, |ui| {
                    crate::harness_board_print_ui::section(
                        ui, state, doc, o, &mut print, &mut asks,
                    );
                });
            crate::harness_display_ui::section(
                ui,
                doc,
                o,
                &i,
                board,
                !selected.is_empty(),
                &mut asks,
            );
            crate::harness_board_compare_ui::section(ui, doc, &i, board, &mut compare, &mut asks);
            ui.separator();
            crate::harness_board_tree_ui::section(ui, state, doc, o, &mut tree, &mut asks);
        });
    state.board_tree = tree;
    state.board_props = props;
    state.board_styles = styles;
    state.board_views = views;
    state.board_print = print;
    state.board_compare.insert(board, compare);
    state.board_options = opts;
    if !open {
        state.harness_nailboard = None;
    }
    for a in asks {
        if let Err(e) = a(state) {
            state.report_error(e);
        }
    }
}

/// The General info of 2D document or report `o` (HDOC-002): name and dates read-only; the
/// scale for a drawing only.
pub(crate) fn general_info(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    fmt: &seized_core::value::DisplayFormat,
    o: &seized_core::object::Object,
    scale: bool,
    asks: &mut Vec<Ask>,
) {
    let board = o.id;
    egui::CollapsingHeader::new(i.tr("General info"))
        .id_salt("harness_board_info")
        .show(ui, |ui| {
            egui::Grid::new("harness_board_info_grid").show(ui, |ui| {
                ui.label(i.tr("Name"));
                ui.label(o.text(hpj::NAME_KEY));
                ui.end_row();
                for (k, label) in [
                    (hpj::CREATED_KEY, "Creation date"),
                    (hpj::MODIFIED_KEY, "Last modification"),
                ] {
                    ui.label(i.tr(label));
                    ui.label(o.get(k).map(|v| v.display(fmt)).unwrap_or_default());
                    ui.end_row();
                }
                for (k, label) in [
                    (hpj::CREATOR_KEY, "Creator"),
                    (hd::REVISION_KEY, "Revision"),
                    (hb::SCALE_KEY, "Scale"),
                    (hpj::DESCRIPTION_KEY, "Description"),
                ] {
                    if k == hb::SCALE_KEY && !scale {
                        continue;
                    }
                    let l = ui.label(i.tr(label));
                    let mut t = o.text(k).to_string();
                    let left = crate::widgets::kept(ui, (board, k), &mut t, |ui, t| {
                        let field = if k == hpj::DESCRIPTION_KEY {
                            crate::widgets::multiline(t)
                        } else {
                            egui::TextEdit::singleline(t)
                        };
                        ui.add(field).labelled_by(l.id)
                    });
                    if left {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.set_board_info(board, k, &t)
                        }));
                    }
                    ui.end_row();
                }
            });
        });
}

/// HDOC-006: the layers, highest first, with their toggles and commands.
fn layers_section(
    ui: &mut egui::Ui,
    doc: &seized_core::object::Document,
    i: &crate::i18n::I18n,
    board: ObjectId,
    has_selection: bool,
    asks: &mut Vec<Ask>,
) {
    egui::CollapsingHeader::new(i.tr("Layers"))
        .id_salt("harness_board_layers")
        .show(ui, |ui| {
            let name_id = egui::Id::unique(("harness_board_new_layer", board));
            let mut name: String = ui.data(|d| d.get_temp(name_id)).unwrap_or_default();
            ui.horizontal(|ui| {
                ui.text_edit_singleline(&mut name);
                if crate::widgets::add_button(ui, i.tr("Add layer"), true) {
                    let n = std::mem::take(&mut name);
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.board_layers("Add layer", |d| bl::add(d, board, &n).map(|(_, c)| vec![c]))
                    }));
                }
                // HDOC-006: Sort overwrites manual assignments, so it asks first.
                let ask = egui::Id::unique(("harness_board_sort", board));
                if ui.data(|d| d.get_temp::<bool>(ask)) == Some(true) {
                    let mut answer = None;
                    ui.label(i.tr("This replaces layers assigned by hand. Sort?"));
                    for (label, yes) in [("Yes", true), ("No", false)] {
                        if ui.button(i.tr(label)).clicked() {
                            answer = Some(yes);
                        }
                    }
                    if answer.is_some() {
                        ui.data_mut(|d| d.remove::<bool>(ask));
                    }
                    if answer == Some(true) {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.board_layers("Sort", |d| Ok(bl::sort(d, board)))
                        }));
                    }
                } else if ui
                    .button(i.tr("Sort"))
                    .on_hover_text(i.tr("Puts every element on its type's layer"))
                    .clicked()
                {
                    ui.data_mut(|d| d.insert_temp(ask, true));
                }
            });
            ui.data_mut(|d| d.insert_temp(name_id, name));
            for l in bl::layers(doc, board).into_iter().rev() {
                let lid = l.id;
                ui.horizontal(|ui| {
                    let mut name = l.text(hd::NAME_KEY).to_string();
                    let label = ui.label(i.tr("Name"));
                    if crate::widgets::kept(ui, lid, &mut name, |ui, t| {
                        ui.add(egui::TextEdit::singleline(t).desired_width(90.0))
                            .labelled_by(label.id)
                    }) {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.board_layers("Rename layer", |_| {
                                Ok(vec![seized_core::command::Change::set(
                                    lid,
                                    hd::NAME_KEY,
                                    seized_core::value::Value::Text(name.trim().into()),
                                )])
                            })
                        }));
                    }
                    for (key, label, on) in [
                        (bl::VISIBLE_KEY, "Visible", bl::visible(l)),
                        (bl::SELECTABLE_KEY, "Selectable", bl::selectable(l)),
                    ] {
                        let mut v = on;
                        if ui.checkbox(&mut v, i.tr(label)).changed() {
                            asks.push(Box::new(move |s: &mut AppState| {
                                s.board_layers(label, |_| {
                                    Ok(vec![seized_core::command::Change::set(
                                        lid,
                                        key,
                                        seized_core::value::Value::Bool(v),
                                    )])
                                })
                            }));
                        }
                    }
                    if ui.radio(bl::is_default(l), i.tr("Default")).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.board_layers("Set as default", |d| Ok(bl::set_default(d, board, lid)))
                        }));
                    }
                    for (up, label) in [(true, "Forward"), (false, "Backward")] {
                        if ui.small_button(i.tr(label)).clicked() {
                            asks.push(Box::new(move |s: &mut AppState| {
                                s.board_layers(label, |d| Ok(bl::shift(d, board, lid, up)))
                            }));
                        }
                    }
                    if ui
                        .add_enabled(has_selection, egui::Button::new(i.tr("Assign")).small())
                        .clicked()
                    {
                        asks.push(Box::new(move |s: &mut AppState| s.assign_board_layer(lid)));
                    }
                    if ui.small_button(i.tr("Remove")).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.board_layers("Remove layer", |d| bl::remove(d, board, lid))
                        }));
                    }
                });
                // The type associations.
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(14.0);
                    let mine = bl::types(l);
                    for t in ElementType::ALL {
                        let mut on = mine.contains(&t);
                        if ui.checkbox(&mut on, i.tr(t.label())).changed() {
                            let mut want = mine.clone();
                            if on {
                                want.push(t);
                            } else {
                                want.retain(|x| *x != t);
                            }
                            asks.push(Box::new(move |s: &mut AppState| {
                                s.board_layers("Type associations", |d| {
                                    Ok(bl::set_types(d, board, lid, &want))
                                })
                            }));
                        }
                    }
                });
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::harness_part_extras as px;

    #[test]
    fn the_tree_hides_selects_zooms_and_goes_to_source() {
        // T10.61 AC: hiding greys the node; the element stays selected for Show. Go to
        // source selects the bundle in the workspace; Zoom to fits the row's elements.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, board) = crate::harness_nailboard_ui::tests::with_nailboard(tmp.path());
        let doc = s.project_doc().unwrap();
        let groups = hb::tree(doc, doc.get(board).unwrap());
        let row = groups
            .iter()
            .flat_map(|g| &g.rows)
            .find(|r| {
                r.source
                    .and_then(|x| doc.get(x))
                    .is_some_and(|o| o.class == hd::PATH_CLASS)
            })
            .unwrap()
            .clone();
        let source = row.source.unwrap();
        s.select_board_elements(board, &row.elements).unwrap();
        assert_eq!(s.element_selection.ids.len(), row.elements.len());
        s.zoom_to_board_elements(board, &row.elements).unwrap();
        assert!(s.zoom_request.is_some());
        s.set_board_state(&row.elements, hd::HIDDEN_KEY, true)
            .unwrap();
        assert_eq!(s.element_selection.ids.len(), row.elements.len());
        assert!(hb::all(
            s.project_doc().unwrap(),
            &row.elements,
            hd::HIDDEN_KEY
        ));
        s.set_board_info(board, hd::REVISION_KEY, "C").unwrap();
        let o = s.project_doc().unwrap().get(board).unwrap();
        assert_eq!(o.text(hd::REVISION_KEY), "C");
        s.board_go_to_source(source).unwrap();
        assert_eq!(s.selection3d, vec![source]);
        assert!(s.open_harness_document_id().is_some());
    }

    #[test]
    fn a_view_comes_back_with_its_highlights_and_h_hides() {
        // HDOC-037 AC: save a view with highlights, clear them, restore the view.
        use seized_core::harness_board_looks as looks;
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, board) = crate::harness_nailboard_ui::tests::with_nailboard(tmp.path());
        let page = s.board_page(board).unwrap();
        let bundle = |s: &AppState| {
            let doc = s.project_doc().unwrap();
            seized_core::graphics::elements(doc, page)
                .into_iter()
                .find(|e| e.text(dc::ROLE_KEY) == "bundle")
                .map(|e| e.id)
                .unwrap()
        };
        let line = bundle(&s);
        s.define_harness_highlight_color("Power", "#ff0000")
            .unwrap();
        s.highlight_board(&[line], Some("Power")).unwrap();
        s.save_board_view(board, "Supply").unwrap();
        s.board_clear_state(board, hd::HIGHLIGHTED_KEY).unwrap();
        s.update_nailboard(board).unwrap();
        let doc = s.project_doc().unwrap();
        assert!(looks::highlighted(doc, page, &s.settings).is_empty());
        let view = looks::views(doc, board)[0].id;
        s.zoom_request = None;
        s.go_to_board_view(board, view).unwrap();
        assert!(s.zoom_request.is_some());
        let doc = s.project_doc().unwrap();
        assert!(looks::highlighted(doc, page, &s.settings).contains_key(&bundle(&s)));
        // Free properties entered here stay through Update; the grid switch is the board's.
        let free = crate::free_ui::new_row("Station", px::FreeType::Text);
        let line = bundle(&s);
        s.set_board_free(&[line], std::slice::from_ref(&free))
            .unwrap();
        s.update_nailboard(board).unwrap();
        let doc = s.project_doc().unwrap();
        let kept = doc.get(bundle(&s)).unwrap().text(hpj::FREE_KEY);
        assert_eq!(px::free_list(kept), [free]);
        let grid = |s: &AppState| s.board_grid(page).map(|g| (g.shown, g.snaps));
        assert_eq!(grid(&s), Some((false, false)));
        s.set_board_grid(page, &[(bl::GLOBAL_GRID_KEY, true)])
            .unwrap();
        assert_eq!(grid(&s), Some((true, true)));
        let line = bundle(&s);
        s.select_board_elements(board, &[line]).unwrap();
        s.set_board_state(&[line], hd::HIDDEN_KEY, true).unwrap();
        assert!(hd::hidden(s.project_doc().unwrap().get(line).unwrap()));
    }

    #[test]
    fn a_library_header_is_chosen_and_placed_with_a_click() {
        // HPRT-038 AC: a header with a text bound to a document property is filled when it is
        // placed, its lower left corner where the click was.
        use seized_core::formula::{Formula, Scope, Step, Type};
        use seized_core::harness_library::ItemType;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, board) = crate::harness_nailboard_ui::tests::with_nailboard(tmp.path());
        let purpose = crate::harness_chooser_ui::Purpose::Drawing(board, false);
        // Without a library there is nothing to choose from.
        assert!(s.choose_part(purpose).is_err());
        s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        let data = seized_core::harness_part::NewItem {
            number: "HDR-1".into(),
            category: "Drawing headers".into(),
            ..Default::default()
        };
        let header = s
            .create_harness_item(ItemType::DrawingHeader, &data)
            .unwrap();
        s.choose_part(purpose).unwrap();
        let offered = |s: &AppState| s.part_chooser.as_ref().unwrap().offered(s);
        // One without a drawing is not offered.
        assert!(offered(&s).is_empty());
        s.open_part_window2d(header).unwrap();
        let frame = seized_geom::Shape::rect(pt(5.0, 5.0), pt(85.0, 25.0));
        s.draw_window2d(vec![frame]).unwrap();
        let text = s.add_window2d_text(pt(10.0, 10.0), "Title").unwrap();
        let name = Formula {
            steps: vec![
                Step::Property {
                    scope: Scope::Document,
                    key: hpj::NAME_KEY.into(),
                    name: "Name".into(),
                    ty: Type::Text,
                },
                Step::Prefix("Drawing ".into()),
            ],
        };
        s.set_window2d(text, seized_core::formula::FORMULA_KEY, name.to_value())
            .unwrap();
        s.harness_w2d = None;
        assert_eq!(offered(&s), [header]);
        s.refer_to_parts(purpose, &[header]).unwrap();
        let page = s.board_page(board).unwrap();
        s.pick_with(page, pt(300.0, 40.0), 1.0, false).unwrap();
        let doc = s.project_doc().unwrap();
        let named = doc.get(board).unwrap().text(hpj::NAME_KEY).to_string();
        let lang = seized_core::value::Lang::new("en");
        let placed = seized_core::graphics::elements(doc, page)
            .into_iter()
            .find(|o| o.get(seized_core::harness_window2d::SHOWN_KEY).is_some())
            .unwrap();
        assert_eq!(
            seized_core::text::content_of(placed, &lang),
            format!("Drawing {named}")
        );
        let at = seized_core::graphics::shape_of(placed)
            .unwrap()
            .bounds()
            .min;
        assert!((at - pt(305.0, 45.0)).length() < 1e-6, "{at:?}");
    }

    #[test]
    fn new_elements_take_the_default_layer_and_flip_mirrors_about_their_middle() {
        // T10.62: a layer added in the window takes the elements placed after it; Flip
        // horizontally turns a line end over end about its middle.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, board) = crate::harness_nailboard_ui::tests::with_nailboard(tmp.path());
        s.board_layers("Add layer", |d| {
            bl::add(d, board, "Base").map(|(_, c)| vec![c])
        })
        .unwrap();
        let page = s.board_page(board).unwrap();
        let (line, c) = seized_core::graphics::new_element(
            page,
            seized_geom::Shape::Line {
                a: seized_geom::Point::new(0.0, 0.0),
                b: seized_geom::Point::new(10.0, 0.0),
            },
        );
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("line", vec![c])
            .unwrap();
        let doc = s.project_doc().unwrap();
        let base = bl::layers(doc, board)[0].id;
        assert_eq!(
            bl::layer_of(doc, doc.get(line).unwrap()).map(|l| l.id),
            Some(base)
        );
        s.element_selection.page = Some(page);
        s.element_selection.ids = [line].into_iter().collect();
        s.flip_elements(page, true).unwrap();
        let doc = s.project_doc().unwrap();
        let Some(seized_geom::Shape::Line { a, b }) =
            seized_core::graphics::shape_of(doc.get(line).unwrap()).cloned()
        else {
            panic!("not a line");
        };
        assert!((a.x - 10.0).abs() < 1e-9 && b.x.abs() < 1e-9, "{a:?} {b:?}");
    }

    #[test]
    fn a_column_hidden_without_a_selection_goes_from_every_table_of_the_kind() {
        // T10.67: with no table selected, Columns acts on every table of the kind.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, board) = crate::harness_nailboard_ui::tests::with_nailboard(tmp.path());
        for y in [300.0, 200.0] {
            s.board_tables(board, "Place table", |d, n| {
                btab::place(
                    d,
                    n,
                    &btab::Spec::new(btab::Kind::Bom),
                    seized_geom::Point::new(0.0, y),
                )
            })
            .unwrap();
        }
        let groups = s.chosen_board_tables(board, btab::Kind::Bom);
        assert_eq!(groups.len(), 2);
        s.board_tables(board, "Columns", |d, n| {
            Ok(btab::set_column(d, n, &groups, "variant", false))
        })
        .unwrap();
        let page = s.board_page(board).unwrap();
        let doc = s.project_doc().unwrap();
        for g in btab::tables(doc, page) {
            let cells = seized_core::harness_table::of(doc, g.id).unwrap().cells;
            assert_eq!(cells[0], ["No.", "Part number", "Quantity/length"]);
        }
    }

    #[test]
    fn an_edited_notes_file_shows_after_update() {
        // T10.68 AC: an edited notes file shows after Update.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, board) = crate::harness_nailboard_ui::tests::with_nailboard(tmp.path());
        let file = tmp.path().join("notes.txt");
        std::fs::write(&file, "Tape;Wrap every 50 mm\n").unwrap();
        let spec = btab::Spec {
            notes: Some(btab::Notes {
                file: file.display().to_string(),
                text: std::fs::read_to_string(&file).unwrap(),
                separator: ';',
                order: Vec::new(),
            }),
            ..btab::Spec::new(btab::Kind::Notes)
        };
        s.board_tables(board, "Place table", |d, n| {
            btab::place(d, n, &spec, seized_geom::Point::new(0.0, 100.0))
        })
        .unwrap();
        std::fs::write(&file, "Tape;Wrap every 50 mm\nClip;Every 200 mm\n").unwrap();
        s.update_nailboard(board).unwrap();
        let page = s.board_page(board).unwrap();
        let doc = s.project_doc().unwrap();
        let g = btab::tables(doc, page)[0].id;
        let cells = seized_core::harness_table::of(doc, g).unwrap().cells;
        assert_eq!(cells.last().unwrap(), &["2", "Clip", "Every 200 mm"]);
    }

    #[test]
    fn a_template_saved_from_one_drawing_fills_another() {
        // T10.69 AC: a new drawing from a template with a wire list has the list filled.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, board) = crate::harness_nailboard_ui::tests::with_nailboard(tmp.path());
        s.board_tables(board, "Place table", |d, n| {
            btab::place(
                d,
                n,
                &btab::Spec::new(btab::Kind::WireList),
                seized_geom::Point::new(0.0, 300.0),
            )
        })
        .unwrap();
        let file = tmp.path().join("board.sst");
        s.save_board_template(board, &file).unwrap();
        let w = s
            .nailboard_wizard_from_open(hpj::DocKind::Nailboard)
            .unwrap();
        let second = s.create_nailboard(&w).unwrap();
        s.apply_board_template(second, &file).unwrap();
        let page = s.board_page(second).unwrap();
        let doc = s.project_doc().unwrap();
        let tables = btab::tables(doc, page);
        assert_eq!(tables.len(), 1);
        assert_eq!(tables[0].text(btab::KIND_KEY), "wire_list");
    }

    #[test]
    fn a_display_set_is_cloned_exported_reimported_and_applied() {
        // T10.70 AC: a cloned set with a changed colour survives export, delete and
        // re-import; applying it draws the board by it.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, board) = crate::harness_nailboard_ui::tests::with_nailboard(tmp.path());
        s.display_sets("Clone", |d| dc::clone_set(d, dc::STANDARD, "Shop"))
            .unwrap();
        s.display_sets("Edit", |d| {
            let mut set = dc::named(d, "Shop").unwrap();
            set.set("control_point.color", dc::Setting::Color(3))?;
            dc::put(d, set)
        })
        .unwrap();
        let file = tmp.path().join("shop.json");
        std::fs::write(&file, dc::export(s.project_doc().unwrap(), "Shop").unwrap()).unwrap();
        s.display_sets("Delete", |d| dc::delete(d, "Shop")).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        s.display_sets("Import", |d| dc::import(d, &text)).unwrap();
        s.apply_display_set(board, "Shop").unwrap();
        let doc = s.project_doc().unwrap();
        assert_eq!(
            dc::active(doc, doc.get(board).unwrap()).color("control_point.color"),
            3
        );
        let page = s.board_page(board).unwrap();
        let points: Vec<i64> = seized_core::graphics::elements(doc, page)
            .iter()
            .filter(|e| e.text(dc::ROLE_KEY) == "control_point")
            .filter_map(|e| {
                e.get(seized_core::format::COLOR_KEY)
                    .and_then(seized_core::value::Value::as_int)
            })
            .collect();
        assert!(
            !points.is_empty() && points.iter().all(|c| *c == 3),
            "{points:?}"
        );
    }
}
