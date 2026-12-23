//! The nailboard environment in the desktop (T10.61; spec HDOC-002, HDOC-004, HDOC-037,
//! HDOC-041, HDOC-048, HDOC-050): the Nailboard window beside the open nailboard's page with
//! its General info and its tree. The tree has the quick actions, the +, -, * and / keys,
//! the context menu (Zoom to, Show, Hide, Hide all but selected, the permanent highlights,
//! Expand and Collapse all, Go to source), and selection on the page.

use std::collections::BTreeSet;

use eframe::egui;
use seized_core::harness_board::{self as hb, Group};
use seized_core::harness_board_bound as bb;
use seized_core::harness_board_dims as bd;
use seized_core::harness_board_layers::{self as bl, ElementType};
use seized_core::harness_board_segments::{self as bs, GapLabel, GridMode};
use seized_core::harness_board_tables as btab;
use seized_core::harness_display as dc;
use seized_core::harness_doc as hd;
use seized_core::harness_nailboard as nb;
use seized_core::harness_project as hpj;
use seized_core::object::ObjectId;

use crate::harness_library_ui::Ask;
use crate::state::AppState;

impl AppState {
    fn board_page(&self, board: ObjectId) -> Result<ObjectId, String> {
        self.project_doc()?
            .get(board)
            .and_then(|o| ObjectId::parse(o.text(nb::PAGE_KEY)))
            .ok_or_else(|| "The nailboard has no page".into())
    }

    /// The General info (HDOC-002) of 2D document `board`: `key` set to `text`.
    pub fn set_board_info(&mut self, board: ObjectId, key: &str, text: &str) -> Result<(), String> {
        let changes = hd::set_info(board, key, text, crate::harness_project_ui::now());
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
        // A hidden or unselectable element leaves the selection.
        if on && key != hd::HIGHLIGHTED_KEY {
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
                    .is_some_and(|o| hd::selectable(o) && !hd::hidden(o))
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

    /// Fan point `f`'s value changed (HDOC-040): the dependent one recomputed, the fans
    /// redrawn.
    pub fn set_fan(
        &mut self,
        board: ObjectId,
        f: ObjectId,
        change: impl FnOnce(&seized_core::object::Object) -> Vec<seized_core::command::Change>,
    ) -> Result<(), String> {
        let changes = change(self.project_doc()?.get(f).ok_or("The fan point is gone")?);
        self.harness_project_commit("Fan point", changes)?;
        self.board_bound(board, "Fan point", |d, page| {
            Ok(bb::draw_fans(
                d,
                board,
                page,
                &bb::positions_on_page(d, page),
            ))
        })
    }

    /// A segment edit of nailboard `board` (HDOC-038, HDOC-043, HDOC-046): stored, then the
    /// board derived again, so it shows at once.
    pub fn board_segments(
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
        self.harness_project_commit(label, changes)?;
        self.update_nailboard(board)
    }

    /// Inner or outer dimension (HDOC-032) of nailboard `board` between control points `a`
    /// and `b`.
    pub fn board_dimension(
        &mut self,
        board: ObjectId,
        a: ObjectId,
        b: ObjectId,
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

    /// A spider diagram command (HDOC-035), then the board's spider diagrams drawn again.
    pub fn board_spider(
        &mut self,
        board: ObjectId,
        label: &str,
        f: impl FnOnce(
            &seized_core::object::Document,
        ) -> Result<Vec<seized_core::command::Change>, String>,
    ) -> Result<(), String> {
        let changes = f(self.project_doc()?)?;
        self.harness_project_commit(label, changes)?;
        self.board_bound(board, label, |d, page| {
            Ok(bd::draw_spiders(d, board, page, true))
        })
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
        let read = |f: &str| std::fs::read_to_string(f).ok();
        self.board_tables(board, "Apply template", |d, n| {
            seized_core::harness_board_template::apply(d, n, &t, &read)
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
        let c = dc::apply(self.project_doc()?, board, name)?;
        self.harness_project_commit("Apply display configuration", vec![c])?;
        self.update_nailboard(board)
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

/// The tree's collapsed groups, kept with the window.
fn collapsed_id() -> egui::Id {
    egui::Id::unique("harness_board_collapsed")
}

/// The Nailboard window of the open nailboard.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(board) = state.harness_nailboard else {
        return;
    };
    // HDOC-039: the comparison's view, kept between frames.
    let mut compare = match state.board_compare.take() {
        Some(v) if v.board == board => v,
        _ => match state.project_doc() {
            Ok(doc) => crate::harness_board_compare_ui::CompareView::new(doc, board),
            Err(_) => return,
        },
    };
    let Ok(doc) = state.project_doc() else { return };
    let Some(o) = doc.get(board) else { return };
    let i = state.i18n.clone();
    let fmt = state.display_format();
    let groups = hb::tree(doc, o);
    let mut asks: Vec<Ask> = Vec::new();
    let mut collapsed: BTreeSet<String> = ctx
        .data_mut(|d| d.get_temp(collapsed_id()))
        .unwrap_or_default();
    let selected = state.element_selection.ids.clone();
    egui::Window::new(format!("{} – {}", i.tr("Nailboard"), o.text(hpj::NAME_KEY)))
        .id(egui::Id::unique("harness_board_window"))
        .default_width(320.0)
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
            // HDOC-002: General info; name and dates read-only.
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
                            ui.label(o.get(k).map(|v| v.display(&fmt)).unwrap_or_default());
                            ui.end_row();
                        }
                        for (k, label) in [
                            (hpj::CREATOR_KEY, "Creator"),
                            (hd::REVISION_KEY, "Revision"),
                            (hb::SCALE_KEY, "Scale"),
                            (hpj::DESCRIPTION_KEY, "Description"),
                        ] {
                            ui.label(i.tr(label));
                            let mut t = o.text(k).to_string();
                            let r = if k == hpj::DESCRIPTION_KEY {
                                ui.add(crate::widgets::multiline(&mut t))
                            } else {
                                ui.text_edit_singleline(&mut t)
                            };
                            if r.lost_focus() && t != o.text(k) {
                                asks.push(Box::new(move |s: &mut AppState| {
                                    s.set_board_info(board, k, &t)
                                }));
                            }
                            ui.end_row();
                        }
                    });
                });
            // HDOC-014: a cable drawing's dimensions with or without the connectors.
            if nb::is_cable_drawing(o) {
                let mut with = seized_core::harness_cable_drawing::with_connectors(o);
                if ui
                    .checkbox(&mut with, i.tr("Dimensions with connectors"))
                    .changed()
                {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.board_segments(board, "Connector mode", |_, _| {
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
            layers_section(ui, doc, &i, board, !selected.is_empty(), &mut asks);
            bound_section(ui, doc, &i, board, &selected, &mut asks);
            segments_section(ui, doc, o, &i, board, &mut asks);
            dims_section(ui, doc, o, &i, board, &mut asks);
            tables_section(ui, doc, o, &i, board, &mut asks);
            display_section(ui, doc, o, &i, board, !selected.is_empty(), &mut asks);
            environment_section(ui, o, &i, board, &mut asks);
            crate::harness_board_compare_ui::section(ui, doc, &i, board, &mut compare, &mut asks);
            ui.separator();
            // HDOC-004: the keys act on the group of the selection.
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
            let selected_group = groups
                .iter()
                .find(|g| {
                    g.rows
                        .iter()
                        .any(|r| r.elements.iter().any(|e| selected.contains(e)))
                })
                .map(|g| g.label.to_string());
            if let Some(g) = selected_group {
                if plus {
                    collapsed.remove(&g);
                }
                if minus {
                    collapsed.insert(g);
                }
            }
            if star {
                collapsed.clear();
            }
            if slash {
                collapsed.extend(groups.iter().map(|g| g.label.to_string()));
            }
            egui::ScrollArea::vertical()
                .max_height(420.0)
                .show(ui, |ui| {
                    tree(
                        ui,
                        state,
                        &i,
                        board,
                        &groups,
                        &mut collapsed,
                        &selected,
                        &mut asks,
                    );
                });
        });
    ctx.data_mut(|d| d.insert_temp(collapsed_id(), collapsed));
    state.board_compare = Some(compare);
    for a in asks {
        if let Err(e) = a(state) {
            state.report_error(e);
        }
    }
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
                if ui.button(i.tr("Add layer")).clicked() {
                    let n = std::mem::take(&mut name);
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.board_layers("Add layer", |d| bl::add(d, board, &n).map(|(_, c)| vec![c]))
                    }));
                }
                // Sort overwrites manual assignments (HDOC-006): the button says so.
                if ui
                    .button(i.tr("Sort"))
                    .on_hover_text(
                        i.tr(
                            "Puts every element on its type's layer, replacing manual assignments",
                        ),
                    )
                    .clicked()
                {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.board_layers("Sort", |d| Ok(bl::sort(d, board)))
                    }));
                }
            });
            ui.data_mut(|d| d.insert_temp(name_id, name));
            for l in bl::layers(doc, board).into_iter().rev() {
                let lid = l.id;
                ui.horizontal(|ui| {
                    let mut name = l.text(hd::NAME_KEY).to_string();
                    let r = ui.add(egui::TextEdit::singleline(&mut name).desired_width(90.0));
                    if r.lost_focus() && name != l.text(hd::NAME_KEY) {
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

/// HDOC-024, HDOC-029, HDOC-030, HDOC-040: binding, nails, part symbols and fan points at a
/// chosen control point.
fn bound_section(
    ui: &mut egui::Ui,
    doc: &seized_core::object::Document,
    i: &crate::i18n::I18n,
    board: ObjectId,
    selected: &indexmap::IndexSet<ObjectId>,
    asks: &mut Vec<Ask>,
) {
    let Some(page) = doc
        .get(board)
        .and_then(|o| ObjectId::parse(o.text(nb::PAGE_KEY)))
    else {
        return;
    };
    let points: Vec<ObjectId> = bb::positions_on_page(doc, page).into_keys().collect();
    if points.is_empty() {
        return;
    }
    egui::CollapsingHeader::new(i.tr("Bound objects, nails and fan points"))
        .id_salt("harness_board_bound")
        .show(ui, |ui| {
            let cp_id = egui::Id::unique(("harness_board_cp", board));
            let mut cp: ObjectId = ui.data(|d| d.get_temp(cp_id)).unwrap_or(points[0]);
            if !points.contains(&cp) {
                cp = points[0];
            }
            egui::ComboBox::from_label(i.tr("Control point"))
                .selected_text(bb::point_label(doc, cp))
                .show_ui(ui, |ui| {
                    for p in &points {
                        ui.selectable_value(&mut cp, *p, bb::point_label(doc, *p));
                    }
                });
            ui.data_mut(|d| d.insert_temp(cp_id, cp));
            let chosen: Vec<ObjectId> = selected.iter().copied().collect();
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        !chosen.is_empty(),
                        egui::Button::new(i.tr("Add to harness")),
                    )
                    .clicked()
                {
                    let es = chosen.clone();
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.board_bound(board, "Add to harness", |d, page| {
                            bb::bind(d, page, &es, cp)
                        })
                    }));
                }
                if ui
                    .add_enabled(
                        !chosen.is_empty(),
                        egui::Button::new(i.tr("Remove from harness")),
                    )
                    .clicked()
                {
                    let es = chosen.clone();
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.board_bound(board, "Remove from harness", |d, _| Ok(bb::unbind(d, &es)))
                    }));
                }
            });
            // HDOC-030: nails.
            let off_id = egui::Id::unique(("harness_board_nail", board));
            let mut offset: f64 = ui.data(|d| d.get_temp(off_id)).unwrap_or(0.0);
            ui.horizontal(|ui| {
                ui.label(i.tr("Nail offset"));
                ui.add(
                    egui::DragValue::new(&mut offset)
                        .range(0.0..=1000.0)
                        .suffix(" mm"),
                );
                if ui.button(i.tr("Place nail")).clicked() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.board_bound(board, "Place nail", |d, page| {
                            bb::nail(d, page, cp, offset, bb::NAIL_SIZE).map(|(_, c)| c)
                        })
                    }));
                }
            });
            ui.data_mut(|d| d.insert_temp(off_id, offset));
            // HDOC-029: a part's symbol beside the control point, bound to it.
            let part_id = egui::Id::unique(("harness_board_part", board));
            let mut part: String = ui.data(|d| d.get_temp(part_id)).unwrap_or_default();
            ui.horizontal(|ui| {
                ui.label(i.tr("Part number"));
                ui.text_edit_singleline(&mut part);
                if ui.button(i.tr("Place part symbol")).clicked() {
                    let number = part.trim().to_string();
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.board_bound(board, "Place part symbol", |d, page| {
                            let p = seized_core::part_reference::stored(d, &number, "")
                                .ok_or("The part is not in the project")?;
                            let at = bb::point_on_page(d, page, cp)
                                .ok_or("The control point is gone")?;
                            let at = seized_geom::Point::new(at.x + 10.0, at.y + 10.0);
                            bb::place_part_symbol(d, page, p.id, at, Some(cp))
                        })
                    }));
                }
            });
            ui.data_mut(|d| d.insert_temp(part_id, part));
            // HDOC-040: fan points.
            if ui.button(i.tr("Add fan point")).clicked() {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.board_bound(board, "Add fan point", |d, page| {
                        bb::add_fan(d, board, page, cp, 2, 10.0)
                    })
                }));
            }
            for f in bb::fans(doc, board) {
                let fid = f.id;
                let (wires, mut span, mut spacing) = bb::fan_values(f);
                ui.horizontal(|ui| {
                    ui.label(format!(
                        "{} ({wires})",
                        bb::point_label(
                            doc,
                            ObjectId::parse(f.text(bb::FAN_AT_KEY)).unwrap_or(fid)
                        )
                    ));
                    let mut fan_in = f.text(bb::FAN_MODE_KEY) == "fan_in";
                    if ui.checkbox(&mut fan_in, i.tr("Fan in")).changed() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.set_fan(board, fid, |o| {
                                vec![seized_core::command::Change::set(
                                    o.id,
                                    bb::FAN_MODE_KEY,
                                    seized_core::value::Value::Text(
                                        if fan_in { "fan_in" } else { "fan_out" }.into(),
                                    ),
                                )]
                            })
                        }));
                    }
                    ui.label(i.tr("Wire span"));
                    if ui
                        .add(egui::DragValue::new(&mut span).range(0.0..=1000.0))
                        .changed()
                    {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.set_fan(board, fid, |o| bb::set_span(o, span))
                        }));
                    }
                    ui.label(i.tr("Wire spacing"));
                    if ui
                        .add(egui::DragValue::new(&mut spacing).range(0.0..=1000.0))
                        .changed()
                    {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.set_fan(board, fid, |o| bb::set_spacing(o, spacing))
                        }));
                    }
                });
            }
        });
}

/// HDOC-038, HDOC-043, HDOC-046: Move segment, Move harness, Shrink segment and the
/// bending radius check.
fn segments_section(
    ui: &mut egui::Ui,
    doc: &seized_core::object::Document,
    o: &seized_core::object::Object,
    i: &crate::i18n::I18n,
    board: ObjectId,
    asks: &mut Vec<Ask>,
) {
    let Some(page) = ObjectId::parse(o.text(nb::PAGE_KEY)) else {
        return;
    };
    let points: Vec<ObjectId> = bb::positions_on_page(doc, page).into_keys().collect();
    if points.is_empty() {
        return;
    }
    egui::CollapsingHeader::new(i.tr("Segments"))
        .id_salt("harness_board_segments")
        .show(ui, |ui| {
            let mut check = bs::checking(o);
            if ui
                .checkbox(&mut check, i.tr("Check bending radii"))
                .changed()
            {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.board_segments(board, "Check bending radii", |_, _| {
                        Ok(vec![seized_core::command::Change::set(
                            board,
                            bs::CHECK_KEY,
                            seized_core::value::Value::Bool(check),
                        )])
                    })
                }));
            }
            let pick = |ui: &mut egui::Ui, salt: &str, label: &str| -> ObjectId {
                let id = egui::Id::unique((salt.to_string(), board));
                let mut cp: ObjectId = ui.data(|d| d.get_temp(id)).unwrap_or(points[0]);
                if !points.contains(&cp) {
                    cp = points[0];
                }
                egui::ComboBox::from_label(i.tr(label))
                    .selected_text(bb::point_label(doc, cp))
                    .show_ui(ui, |ui| {
                        for p in &points {
                            ui.selectable_value(&mut cp, *p, bb::point_label(doc, *p));
                        }
                    });
                ui.data_mut(|d| d.insert_temp(id, cp));
                cp
            };
            let cp = pick(ui, "harness_board_seg_cp", "Control point");
            // HDOC-043: Move segment with the radial grid.
            let state_id = egui::Id::unique(("harness_board_seg_state", board));
            let (mut angle, mut mode_k, mut dx, mut dy): (f64, usize, f64, f64) = ui
                .data(|d| d.get_temp(state_id))
                .unwrap_or((0.0, 3, 0.0, 0.0));
            let step = bl::environment(o, bl::ROTATION_STEP_KEY);
            ui.horizontal(|ui| {
                ui.label(i.tr("Angle"));
                ui.add(
                    egui::DragValue::new(&mut angle)
                        .range(-360.0..=360.0)
                        .suffix(" °"),
                );
                egui::ComboBox::from_id_salt(("harness_board_grid", board))
                    .selected_text(i.tr(GridMode::ALL[mode_k].label()))
                    .show_ui(ui, |ui| {
                        for (k, m) in GridMode::ALL.iter().enumerate() {
                            ui.selectable_value(&mut mode_k, k, i.tr(m.label()));
                        }
                    });
                if ui.button(i.tr("Move segment")).clicked() {
                    let mode = GridMode::ALL[mode_k];
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.board_segments(board, "Move segment", |_, n| {
                            Ok(bs::move_segment(n, cp, angle, step, mode))
                        })
                    }));
                }
            });
            // HDOC-043: the part holding the control point moved.
            ui.horizontal(|ui| {
                ui.label("X");
                ui.add(egui::DragValue::new(&mut dx).suffix(" mm"));
                ui.label("Y");
                ui.add(egui::DragValue::new(&mut dy).suffix(" mm"));
                if ui.button(i.tr("Move harness")).clicked() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.board_segments(board, "Move harness", |_, n| {
                            Ok(bs::move_part(n, cp, [dx, dy]))
                        })
                    }));
                }
            });
            ui.data_mut(|d| d.insert_temp(state_id, (angle, mode_k, dx, dy)));
            // HDOC-046: Shrink segment between this control point and another.
            let other = pick(ui, "harness_board_seg_other", "Second control point");
            let shrink_id = egui::Id::unique(("harness_board_shrink", board));
            let (mut shrinking, mut gap, mut label_k): (f64, f64, usize) = ui
                .data(|d| d.get_temp(shrink_id))
                .unwrap_or((100.0, 20.0, 0));
            ui.horizontal(|ui| {
                ui.label(i.tr("Shrinking"));
                ui.add(
                    egui::DragValue::new(&mut shrinking)
                        .range(0.0..=100_000.0)
                        .suffix(" mm"),
                );
                ui.label(i.tr("Gap length"));
                ui.add(
                    egui::DragValue::new(&mut gap)
                        .range(0.0..=100_000.0)
                        .suffix(" mm"),
                );
            });
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt(("harness_board_gap_label", board))
                    .selected_text(i.tr(GapLabel::ALL[label_k].label()))
                    .show_ui(ui, |ui| {
                        for (k, g) in GapLabel::ALL.iter().enumerate() {
                            ui.selectable_value(&mut label_k, k, i.tr(g.label()));
                        }
                    });
                if ui.button(i.tr("Shrink segment")).clicked() {
                    let sh = bs::Shrink {
                        a: cp,
                        b: other,
                        shrinking,
                        gap,
                        label: GapLabel::ALL[label_k],
                    };
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.board_segments(board, "Shrink segment", |d, n| bs::shrink(d, n, sh))
                    }));
                }
                if ui.button(i.tr("Delete gap")).clicked() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.board_segments(board, "Delete gap", |_, n| Ok(bs::unshrink(n, cp, other)))
                    }));
                }
            });
            ui.data_mut(|d| d.insert_temp(shrink_id, (shrinking, gap, label_k)));
        });
}

/// HDOC-032, HDOC-035: board dimensions and spider diagrams.
fn dims_section(
    ui: &mut egui::Ui,
    doc: &seized_core::object::Document,
    o: &seized_core::object::Object,
    i: &crate::i18n::I18n,
    board: ObjectId,
    asks: &mut Vec<Ask>,
) {
    let Some(page) = ObjectId::parse(o.text(nb::PAGE_KEY)) else {
        return;
    };
    let points: Vec<ObjectId> = bb::positions_on_page(doc, page).into_keys().collect();
    // The special components of the sources' documents.
    let components: Vec<ObjectId> = nb::sources(o)
        .iter()
        .map(|s| s.document)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .flat_map(|d| doc.children(d))
        .filter(|p| p.class == hd::PLACEMENT_CLASS)
        .filter(|p| hd::item_type(p).is_some_and(|t| t.is_special_component()))
        .map(|p| p.id)
        .collect();
    egui::CollapsingHeader::new(i.tr("Dimensions and spider diagrams"))
        .id_salt("harness_board_dims")
        .show(ui, |ui| {
            if points.len() >= 2 {
                let id = egui::Id::unique(("harness_board_dim", board));
                let (mut a, mut b, mut inner, mut offset): (ObjectId, ObjectId, bool, f64) = ui
                    .data(|d| d.get_temp(id))
                    .unwrap_or((points[0], points[1], false, 15.0));
                for (v, label, salt) in [(&mut a, "From", "dim_a"), (&mut b, "To", "dim_b")] {
                    if !points.contains(v) {
                        *v = points[0];
                    }
                    egui::ComboBox::from_id_salt((salt, board))
                        .selected_text(format!("{}: {}", i.tr(label), bb::point_label(doc, *v)))
                        .show_ui(ui, |ui| {
                            for p in &points {
                                ui.selectable_value(v, *p, bb::point_label(doc, *p));
                            }
                        });
                }
                ui.horizontal(|ui| {
                    ui.checkbox(&mut inner, i.tr("Inner dimension"));
                    if !inner {
                        ui.label(i.tr("Offset"));
                        ui.add(egui::DragValue::new(&mut offset).suffix(" mm"));
                    }
                    if ui.button(i.tr("Dimension")).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.board_dimension(board, a, b, inner, offset)
                        }));
                    }
                });
                ui.data_mut(|d| d.insert_temp(id, (a, b, inner, offset)));
            }
            ui.separator();
            if !components.is_empty() {
                let id = egui::Id::unique(("harness_board_spider", board));
                let (mut comp, mut x, mut y): (ObjectId, f64, f64) = ui
                    .data(|d| d.get_temp(id))
                    .unwrap_or((components[0], 50.0, 50.0));
                if !components.contains(&comp) {
                    comp = components[0];
                }
                let name = |c: ObjectId| {
                    doc.get(c)
                        .map(|p| p.text(hd::NAME_KEY).to_string())
                        .unwrap_or_default()
                };
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt(("spider_comp", board))
                        .selected_text(name(comp))
                        .show_ui(ui, |ui| {
                            for c in &components {
                                ui.selectable_value(&mut comp, *c, name(*c));
                            }
                        });
                    ui.label("X");
                    ui.add(egui::DragValue::new(&mut x).suffix(" mm"));
                    ui.label("Y");
                    ui.add(egui::DragValue::new(&mut y).suffix(" mm"));
                    if ui.button(i.tr("Place spider diagram")).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.board_spider(board, "Spider diagram", |d| {
                                bd::new_spider(d, board, comp, seized_geom::Point::new(x, y))
                                    .map(|(_, c)| vec![c])
                            })
                        }));
                    }
                });
                ui.data_mut(|d| d.insert_temp(id, (comp, x, y)));
            }
            for sp in bd::spiders(doc, board) {
                let sid = sp.id;
                let comp = ObjectId::parse(sp.text(bd::SPIDER_OF_KEY))
                    .and_then(|c| doc.get(c))
                    .map(|c| c.text(hd::NAME_KEY).to_string())
                    .unwrap_or_default();
                ui.horizontal(|ui| {
                    ui.strong(comp);
                    if ui.small_button(i.tr("Remove")).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.board_bound(board, "Remove spider diagram", |d, page| {
                                Ok(bd::remove_spider(d, page, sid))
                            })
                        }));
                    }
                });
                for (w, _, text) in bd::legs(doc, sp) {
                    let mut t = text.clone();
                    let r = ui.text_edit_singleline(&mut t);
                    if r.lost_focus() && t != text {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.board_spider(board, "Leg text", |d| {
                                let o = d.get(sid).ok_or("The spider diagram is gone")?;
                                Ok(vec![bd::set_leg_text(o, w, &t)])
                            })
                        }));
                    }
                }
            }
        });
}

/// HDOC-023, HDOC-025, HDOC-026: board tables, their columns, and balloons.
fn tables_section(
    ui: &mut egui::Ui,
    doc: &seized_core::object::Document,
    o: &seized_core::object::Object,
    i: &crate::i18n::I18n,
    board: ObjectId,
    asks: &mut Vec<Ask>,
) {
    let Some(page) = ObjectId::parse(o.text(nb::PAGE_KEY)) else {
        return;
    };
    egui::CollapsingHeader::new(i.tr("Tables and balloons"))
        .id_salt("harness_board_tables")
        .show(ui, |ui| {
            let id = egui::Id::unique(("harness_board_table", board));
            let (mut k, mut x, mut y): (usize, f64, f64) =
                ui.data(|d| d.get_temp(id)).unwrap_or((0, 20.0, 200.0));
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt(("board_table_kind", board))
                    .selected_text(i.tr(btab::Kind::ALL[k].label()))
                    .show_ui(ui, |ui| {
                        for (n, kind) in btab::Kind::ALL.iter().enumerate() {
                            ui.selectable_value(&mut k, n, i.tr(kind.label()));
                        }
                    });
                ui.label("X");
                ui.add(egui::DragValue::new(&mut x).suffix(" mm"));
                ui.label("Y");
                ui.add(egui::DragValue::new(&mut y).suffix(" mm"));
            });
            ui.data_mut(|d| d.insert_temp(id, (k, x, y)));
            let kind = btab::Kind::ALL[k];
            // The subject: a control point (content) or a connectable object; or the notes
            // file with its separator (HDOC-027, HDOC-028).
            let subject_id = egui::Id::unique(("harness_board_subject", board));
            let mut subject: Option<ObjectId> = ui.data(|d| d.get_temp(subject_id)).flatten();
            let choices: Vec<ObjectId> = match kind {
                btab::Kind::Content => bb::positions_on_page(doc, page).into_keys().collect(),
                btab::Kind::Connector => nb::sources(o)
                    .iter()
                    .flat_map(|s| seized_core::harness_groups::members(doc, s.document, s.harness))
                    .filter(|m| doc.get(*m).is_some_and(|p| p.class == hd::PLACEMENT_CLASS))
                    .collect(),
                _ => Vec::new(),
            };
            let name = |c: ObjectId| match kind {
                btab::Kind::Content => bb::point_label(doc, c),
                _ => doc
                    .get(c)
                    .map(|p| p.text(hd::NAME_KEY).to_string())
                    .unwrap_or_default(),
            };
            if !choices.is_empty() {
                if subject.is_none_or(|x| !choices.contains(&x)) {
                    subject = Some(choices[0]);
                }
                egui::ComboBox::from_id_salt(("board_table_subject", board))
                    .selected_text(subject.map(name).unwrap_or_default())
                    .show_ui(ui, |ui| {
                        for c in &choices {
                            ui.selectable_value(&mut subject, Some(*c), name(*c));
                        }
                    });
            }
            ui.data_mut(|d| d.insert_temp(subject_id, subject));
            let notes_id = egui::Id::unique(("harness_board_notes", board));
            let (mut file, mut sep): (String, String) = ui
                .data(|d| d.get_temp(notes_id))
                .unwrap_or((String::new(), ";".into()));
            if kind == btab::Kind::Notes {
                ui.horizontal(|ui| {
                    ui.label(i.tr("Notes file"));
                    ui.text_edit_singleline(&mut file);
                    ui.label(i.tr("Separator"));
                    ui.add(egui::TextEdit::singleline(&mut sep).desired_width(20.0));
                });
            }
            ui.data_mut(|d| d.insert_temp(notes_id, (file.clone(), sep.clone())));
            if ui.button(i.tr("Place table")).clicked() {
                let subject = subject.filter(|_| kind.needs_subject());
                asks.push(Box::new(move |s: &mut AppState| {
                    let notes = if kind == btab::Kind::Notes {
                        let text = std::fs::read_to_string(file.trim())
                            .map_err(|e| format!("{}: {e}", file.trim()))?;
                        Some((
                            file.trim().to_string(),
                            text,
                            sep.chars().next().unwrap_or(';'),
                        ))
                    } else {
                        None
                    };
                    let spec = btab::Spec {
                        subject,
                        notes,
                        ..btab::Spec::new(kind)
                    };
                    s.board_tables(board, "Place table", |d, n| {
                        btab::place(d, n, &spec, seized_geom::Point::new(x, y))
                    })
                }));
            }
            // HDOC-019: each placed table's filter, as text.
            for g in btab::tables(doc, page) {
                let gid = g.id;
                let label = btab::Kind::of(g.text(btab::KIND_KEY)).map_or("", |k| k.label());
                let fid = egui::Id::unique(("harness_board_filter", gid));
                let mut text: String = ui
                    .data(|d| d.get_temp(fid))
                    .unwrap_or_else(|| g.text(btab::FILTER_KEY).to_string());
                ui.horizontal(|ui| {
                    ui.label(format!("{} – {}", i.tr(label), i.tr("Filter")));
                    let r = ui.text_edit_singleline(&mut text);
                    if r.lost_focus() && text != g.text(btab::FILTER_KEY) {
                        let t = text.clone();
                        asks.push(Box::new(move |s: &mut AppState| {
                            let f = seized_core::table_filter::parse(&t)?;
                            s.board_tables(board, "Filter", |d, n| btab::set_filter(d, n, gid, f))
                        }));
                    }
                });
                ui.data_mut(|d| d.insert_temp(fid, text));
            }
            raster_controls(ui, doc, i, board, asks);
            header_controls(ui, doc, i, board, page, asks);
            template_controls(ui, i, board, asks);
            // HDOC-023: Columns, for the selected tables of the kind, else all of it.
            ui.horizontal_wrapped(|ui| {
                ui.label(i.tr("Columns"));
                for (key, caption) in kind.columns() {
                    for (label, shown) in [("Show", true), ("Hide", false)] {
                        if ui
                            .small_button(format!("{} {}", i.tr(label), i.tr(caption)))
                            .clicked()
                        {
                            let key = *key;
                            asks.push(Box::new(move |s: &mut AppState| {
                                let groups = s.chosen_board_tables(board, kind);
                                s.board_tables(board, "Columns", |d, n| {
                                    Ok(btab::set_column(d, n, &groups, key, shown))
                                })
                            }));
                        }
                    }
                }
            });
            // HDOC-025: balloons.
            ui.horizontal(|ui| {
                if ui.button(i.tr("Balloons for all")).clicked() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.board_tables(board, "Balloons", |d, n| btab::balloons(d, n, None))
                    }));
                }
                if ui.button(i.tr("Balloons for selected")).clicked() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        let only = s.selected_board_placements();
                        if only.is_empty() {
                            return Err("Select the parts' symbols on the board".into());
                        }
                        s.board_tables(board, "Balloons", |d, n| btab::balloons(d, n, Some(&only)))
                    }));
                }
            });
        });
}

/// HDOC-033: each drawing header's fields, locked to the General info or unlocked with an
/// own value.
fn header_controls(
    ui: &mut egui::Ui,
    doc: &seized_core::object::Document,
    i: &crate::i18n::I18n,
    board: ObjectId,
    page: ObjectId,
    asks: &mut Vec<Ask>,
) {
    let Some(o) = doc.get(board) else { return };
    for g in btab::tables(doc, page)
        .into_iter()
        .filter(|g| btab::Kind::of(g.text(btab::KIND_KEY)) == Some(btab::Kind::Header))
    {
        let gid = g.id;
        let spec = btab::Spec::of(g);
        ui.separator();
        ui.label(i.tr("Drawing header"));
        for (field, value) in btab::header_fields(o) {
            let own = spec
                .header
                .iter()
                .find(|(f, _)| f == field)
                .map(|(_, v)| v.clone());
            ui.horizontal(|ui| {
                let mut locked = own.is_none();
                ui.label(i.tr(field));
                if ui.checkbox(&mut locked, i.tr("Lock value")).changed() {
                    let v = (!locked).then(|| value.clone());
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.board_tables(board, "Lock value", |d, n| {
                            btab::set_header_field(d, n, gid, field, v.as_deref())
                        })
                    }));
                }
                if let Some(mut t) = own.clone() {
                    let r = ui.text_edit_singleline(&mut t);
                    if r.lost_focus() && Some(&t) != own.as_ref() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.board_tables(board, "Header", |d, n| {
                                btab::set_header_field(d, n, gid, field, Some(&t))
                            })
                        }));
                    }
                } else {
                    ui.weak(value);
                }
            });
        }
    }
}

/// HDOC-009: save the drawing as a template, or apply one.
fn template_controls(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    board: ObjectId,
    asks: &mut Vec<Ask>,
) {
    ui.separator();
    let id = egui::Id::unique(("harness_board_template", board));
    let mut path: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    ui.horizontal(|ui| {
        ui.label(i.tr("Template"));
        ui.text_edit_singleline(&mut path);
        let p = std::path::PathBuf::from(path.trim());
        if ui.button(i.tr("Save as template")).clicked() {
            let p = p.clone();
            asks.push(Box::new(move |s: &mut AppState| {
                s.save_board_template(board, &p)
            }));
        }
        if ui.button(i.tr("Apply template")).clicked() {
            asks.push(Box::new(move |s: &mut AppState| {
                s.apply_board_template(board, &p)
            }));
        }
    });
    ui.data_mut(|d| d.insert_temp(id, path));
}

/// HDOC-011 … HDOC-013, HDOC-018: the display configuration sets, their settings, and
/// applying one.
fn display_section(
    ui: &mut egui::Ui,
    doc: &seized_core::object::Document,
    o: &seized_core::object::Object,
    i: &crate::i18n::I18n,
    board: ObjectId,
    has_selection: bool,
    asks: &mut Vec<Ask>,
) {
    egui::CollapsingHeader::new(i.tr("Display configuration"))
        .id_salt("harness_board_display")
        .show(ui, |ui| {
            let sets = dc::sets(doc);
            let current = dc::active(doc, o).name;
            let id = egui::Id::unique(("harness_display_chosen", board));
            let mut chosen: String = ui
                .data(|d| d.get_temp(id))
                .unwrap_or_else(|| current.clone());
            if !sets.iter().any(|s| s.name == chosen) {
                chosen = current.clone();
            }
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt(("harness_display_set", board))
                    .selected_text(&chosen)
                    .show_ui(ui, |ui| {
                        for s in &sets {
                            ui.selectable_value(&mut chosen, s.name.clone(), &s.name);
                        }
                    });
                if ui.button(i.tr("Apply")).clicked() {
                    let n = chosen.clone();
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.apply_display_set(board, &n)
                    }));
                }
                if ui.button(i.tr("Set as default")).clicked() {
                    let n = chosen.clone();
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.display_sets("Set as default", |d| dc::set_default(d, &n))
                    }));
                }
                if ui.button(i.tr("Delete")).clicked() {
                    let n = chosen.clone();
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.display_sets("Delete display configuration", |d| dc::delete(d, &n))
                    }));
                }
            });
            ui.label(format!("{} {}", i.tr("Drawn by"), current));
            // Add, clone, rename; export and import.
            let name_id = egui::Id::unique(("harness_display_name", board));
            let (mut name, mut path): (String, String) =
                ui.data(|d| d.get_temp(name_id)).unwrap_or_default();
            ui.horizontal(|ui| {
                ui.text_edit_singleline(&mut name);
                let n = name.trim().to_string();
                let from = chosen.clone();
                if ui.button(i.tr("Add")).clicked() {
                    let n = n.clone();
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.display_sets("Add display configuration", |d| {
                            if dc::named(d, &n).is_some() {
                                return Err(format!("There is a set {n} already"));
                            }
                            dc::put(d, dc::DisplaySet::new(&n))
                        })
                    }));
                }
                if ui.button(i.tr("Clone")).clicked() {
                    let (n, from) = (n.clone(), from.clone());
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.display_sets("Clone display configuration", |d| {
                            dc::clone_set(d, &from, &n)
                        })
                    }));
                }
                if ui.button(i.tr("Rename")).clicked() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.display_sets("Rename display configuration", |d| dc::rename(d, &from, &n))
                    }));
                }
            });
            ui.horizontal(|ui| {
                ui.label(i.tr("File"));
                ui.text_edit_singleline(&mut path);
                let p = std::path::PathBuf::from(path.trim());
                if ui.button(i.tr("Export")).clicked() {
                    let (p, n) = (p.clone(), chosen.clone());
                    asks.push(Box::new(move |s: &mut AppState| {
                        let text = dc::export(s.project_doc()?, &n)?;
                        std::fs::write(&p, text).map_err(|e| format!("{}: {e}", p.display()))
                    }));
                }
                if ui.button(i.tr("Import")).clicked() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        let text = std::fs::read_to_string(&p)
                            .map_err(|e| format!("{}: {e}", p.display()))?;
                        s.display_sets("Import display configuration", |d| dc::import(d, &text))
                    }));
                }
            });
            ui.data_mut(|d| d.insert_temp(name_id, (name, path)));
            ui.data_mut(|d| d.insert_temp(id, chosen.clone()));
            // The chosen set's settings; switches hide what they turn off (HDOC-012).
            if let Some(set) = sets.iter().find(|s| s.name == chosen) {
                egui::Grid::new(("harness_display_settings", board)).show(ui, |ui| {
                    for def in set.shown() {
                        ui.label(i.tr(def.label));
                        let mut v = set.get(def.key);
                        let changed = match &mut v {
                            dc::Setting::Color(c) => {
                                ui.add(egui::DragValue::new(c).range(0..=255)).changed()
                            }
                            dc::Setting::Bool(b) => ui.checkbox(b, "").changed(),
                            dc::Setting::Number(x) => {
                                ui.add(egui::DragValue::new(x).speed(0.5)).changed()
                            }
                            dc::Setting::Text(t) => ui.text_edit_singleline(t).lost_focus(),
                        };
                        if changed {
                            let mut edited = set.clone();
                            let key = def.key;
                            asks.push(Box::new(move |s: &mut AppState| {
                                edited.set(key, v)?;
                                s.display_sets("Display configuration", |d| dc::put(d, edited))
                            }));
                        }
                        ui.end_row();
                    }
                });
            }
            if let Some(set) = sets.iter().find(|s| s.name == chosen) {
                decorations_editor(ui, i, set, asks);
                numbering_editor(ui, i, set, asks);
            }
            ui.horizontal(|ui| {
                for (label, on) in [
                    ("Avoid display configuration", true),
                    ("Follow display configuration", false),
                ] {
                    if ui
                        .add_enabled(has_selection, egui::Button::new(i.tr(label)))
                        .clicked()
                    {
                        asks.push(Box::new(move |s: &mut AppState| s.set_avoid_display(on)));
                    }
                }
            });
        });
}

/// HDOC-016: the set's connector decorations. A condition is a free property equal to a
/// text; the value shown is a free property; both are formulas (ADR-0163).
fn decorations_editor(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    set: &dc::DisplaySet,
    asks: &mut Vec<Ask>,
) {
    use seized_core::formula::{Formula, Step};
    egui::CollapsingHeader::new(i.tr("Decorations"))
        .id_salt(("harness_display_decorations", set.name.clone()))
        .show(ui, |ui| {
            let list = set
                .decorations
                .get("connector")
                .cloned()
                .unwrap_or_default();
            for (k, d) in list.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(format!(
                        "{} – {} {} ({})",
                        d.name,
                        d.text,
                        d.value.as_ref().map(Formula::describe).unwrap_or_default(),
                        i.tr(d.orientation.label())
                    ));
                    if ui.small_button(i.tr("Remove")).clicked() {
                        let mut edited = set.clone();
                        asks.push(Box::new(move |s: &mut AppState| {
                            if let Some(v) = edited.decorations.get_mut("connector") {
                                v.remove(k);
                            }
                            s.display_sets("Decorations", |d| dc::put(d, edited))
                        }));
                    }
                });
            }
            let id = egui::Id::unique(("harness_decoration_draft", set.name.clone()));
            let (mut name, mut prop, mut equals, mut text, mut shown, mut orient, mut priority): (
                String,
                String,
                String,
                String,
                String,
                usize,
                i64,
            ) = ui.data(|d| d.get_temp(id)).unwrap_or_default();
            egui::Grid::new(("harness_decoration_grid", set.name.clone())).show(ui, |ui| {
                for (label, v) in [
                    ("Name", &mut name),
                    ("Shown when free property", &mut prop),
                    ("equals", &mut equals),
                    ("Text", &mut text),
                    ("Value of free property", &mut shown),
                ] {
                    ui.label(i.tr(label));
                    ui.text_edit_singleline(v);
                    ui.end_row();
                }
                ui.label(i.tr("Orientation"));
                egui::ComboBox::from_id_salt(("harness_decoration_orient", set.name.clone()))
                    .selected_text(i.tr(dc::Orientation::ALL[orient].label()))
                    .show_ui(ui, |ui| {
                        for (n, o) in dc::Orientation::ALL.iter().enumerate() {
                            ui.selectable_value(&mut orient, n, i.tr(o.label()));
                        }
                    });
                ui.end_row();
                ui.label(i.tr("Priority"));
                ui.add(egui::DragValue::new(&mut priority));
                ui.end_row();
            });
            if ui.button(i.tr("Add decoration")).clicked() {
                let condition = (!prop.trim().is_empty()).then(|| Formula {
                    steps: vec![Step::Free(prop.trim().into()), Step::Equals(equals.clone())],
                });
                let value = (!shown.trim().is_empty()).then(|| Formula {
                    steps: vec![Step::Free(shown.trim().into())],
                });
                let d = dc::Decoration {
                    name: name.trim().to_string(),
                    condition,
                    text: text.clone(),
                    value,
                    orientation: dc::Orientation::ALL[orient],
                    priority,
                    margin: 6.0,
                    color: 0,
                };
                let mut edited = set.clone();
                asks.push(Box::new(move |s: &mut AppState| {
                    if d.name.is_empty() {
                        return Err("A decoration needs a name".into());
                    }
                    edited
                        .decorations
                        .entry("connector".into())
                        .or_default()
                        .push(d);
                    s.display_sets("Decorations", |doc| dc::put(doc, edited))
                }));
            }
            ui.data_mut(|d| d.insert_temp(id, (name, prop, equals, text, shown, orient, priority)));
        });
}

/// HDOC-015: item numbering per part type: prefix, suffix and range delimiter.
fn numbering_editor(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    set: &dc::DisplaySet,
    asks: &mut Vec<Ask>,
) {
    use seized_core::harness_library::ItemType;
    egui::CollapsingHeader::new(i.tr("Item numbers"))
        .id_salt(("harness_display_numbering", set.name.clone()))
        .show(ui, |ui| {
            egui::Grid::new(("harness_numbering_grid", set.name.clone())).show(ui, |ui| {
                for h in ["Type", "Prefix", "Suffix", "Delimiter"] {
                    ui.strong(i.tr(h));
                }
                ui.end_row();
                for t in [
                    ItemType::Connector,
                    ItemType::Terminal,
                    ItemType::Splice,
                    ItemType::Label,
                    ItemType::CableTie,
                ] {
                    let key = t.key().to_string();
                    let mut n = set.numbering.get(&key).cloned().unwrap_or_default();
                    ui.label(i.tr(t.label()));
                    let mut changed = false;
                    for v in [&mut n.prefix, &mut n.suffix, &mut n.delimiter] {
                        changed |= ui
                            .add(egui::TextEdit::singleline(v).desired_width(50.0))
                            .lost_focus();
                    }
                    if changed && set.numbering.get(&key) != Some(&n) {
                        let mut edited = set.clone();
                        asks.push(Box::new(move |s: &mut AppState| {
                            if n == dc::Numbering::default() {
                                edited.numbering.remove(&key);
                            } else {
                                edited.numbering.insert(key, n);
                            }
                            s.display_sets("Item numbers", |d| dc::put(d, edited))
                        }));
                    }
                    ui.end_row();
                }
            });
        });
}

/// HDOC-034: the raster, one per drawing.
fn raster_controls(
    ui: &mut egui::Ui,
    doc: &seized_core::object::Document,
    i: &crate::i18n::I18n,
    board: ObjectId,
    asks: &mut Vec<Ask>,
) {
    use seized_core::harness_board_raster::{self as br, Raster};
    ui.separator();
    if let Some(r) = br::of_board(doc, board) {
        let rid = r.id;
        ui.horizontal(|ui| {
            ui.label(i.tr("Raster"));
            if ui.small_button(i.tr("Remove")).clicked() {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.board_bound(board, "Remove raster", |d, page| {
                        let key = rid.0.to_string();
                        let mut v: Vec<seized_core::command::Change> =
                            seized_core::graphics::elements(d, page)
                                .into_iter()
                                .filter(|e| e.text(nb::OF_KEY) == key)
                                .map(|e| seized_core::command::Change::Remove(e.id))
                                .collect();
                        v.push(seized_core::command::Change::Remove(rid));
                        Ok(v)
                    })
                }));
            }
        });
        return;
    }
    let id = egui::Id::unique(("harness_board_raster", board));
    let (mut x, mut y, mut w, mut h, mut cols, mut rows): (f64, f64, f64, f64, u32, u32) = ui
        .data(|d| d.get_temp(id))
        .unwrap_or((10.0, 10.0, 800.0, 400.0, 8, 4));
    ui.horizontal_wrapped(|ui| {
        for (v, label) in [
            (&mut x, "X"),
            (&mut y, "Y"),
            (&mut w, "Width"),
            (&mut h, "Height"),
        ] {
            ui.label(i.tr(label));
            ui.add(egui::DragValue::new(v).suffix(" mm"));
        }
        ui.label(i.tr("Columns"));
        ui.add(egui::DragValue::new(&mut cols).range(1..=52));
        ui.label(i.tr("Rows"));
        ui.add(egui::DragValue::new(&mut rows).range(1..=52));
        if ui.button(i.tr("Place raster")).clicked() {
            let r = Raster {
                at: seized_geom::Point::new(x, y),
                size: (w, h),
                columns: cols,
                rows,
                reverse: false,
            };
            asks.push(Box::new(move |s: &mut AppState| {
                s.board_tables(board, "Place raster", |d, n| br::place(d, n, r))
            }));
        }
    });
    ui.data_mut(|d| d.insert_temp(id, (x, y, w, h, cols, rows)));
}

/// HDOC-010: the environment's grids.
fn environment_section(
    ui: &mut egui::Ui,
    o: &seized_core::object::Object,
    i: &crate::i18n::I18n,
    board: ObjectId,
    asks: &mut Vec<Ask>,
) {
    use seized_core::value::Value;
    egui::CollapsingHeader::new(i.tr("Environment"))
        .id_salt("harness_board_environment")
        .show(ui, |ui| {
            let mut grid = o.get(bl::GLOBAL_GRID_KEY).and_then(Value::as_bool) == Some(true);
            if ui.checkbox(&mut grid, i.tr("Show global grid")).changed() {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.board_layers("Global grid", |_| {
                        Ok(vec![seized_core::command::Change::set(
                            board,
                            bl::GLOBAL_GRID_KEY,
                            Value::Bool(grid),
                        )])
                    })
                }));
            }
            for (key, label, suffix) in [
                (bl::ROTATION_STEP_KEY, "Local rotation grid: segment", " °"),
                (bl::GAP_DISTANCE_KEY, "Local gap grid: distance", " mm"),
                (bl::GAP_SEGMENTS_KEY, "Local gap grid: segmentation", ""),
            ] {
                ui.horizontal(|ui| {
                    ui.label(i.tr(label));
                    let mut v = bl::environment(o, key);
                    if ui
                        .add(
                            egui::DragValue::new(&mut v)
                                .range(0.0..=10_000.0)
                                .suffix(suffix),
                        )
                        .changed()
                    {
                        let value = if key == bl::GAP_SEGMENTS_KEY {
                            Value::Int(v.round().max(1.0) as i64)
                        } else {
                            Value::Dec(v)
                        };
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.board_layers("Environment", |_| {
                                Ok(vec![seized_core::command::Change::set(board, key, value)])
                            })
                        }));
                    }
                });
            }
        });
}

#[allow(clippy::too_many_arguments)]
fn tree(
    ui: &mut egui::Ui,
    state: &AppState,
    i: &crate::i18n::I18n,
    board: ObjectId,
    groups: &[Group],
    collapsed: &mut BTreeSet<String>,
    selected: &indexmap::IndexSet<ObjectId>,
    asks: &mut Vec<Ask>,
) {
    let Ok(doc) = state.project_doc() else { return };
    for g in groups {
        let shut = collapsed.contains(g.label);
        let head = format!(
            "{} {} ({})",
            if shut { "+" } else { "-" },
            i.tr(g.label),
            g.rows.len()
        );
        if ui.selectable_label(false, head).clicked() {
            if shut {
                collapsed.remove(g.label);
            } else {
                collapsed.insert(g.label.to_string());
            }
        }
        if shut {
            continue;
        }
        for r in &g.rows {
            let elements = r.elements.clone();
            let hidden = hb::all(doc, &elements, hd::HIDDEN_KEY);
            let resp = ui.horizontal(|ui| {
                ui.add_space(14.0);
                let label = if r.label.is_empty() {
                    i.tr(g.label).to_string()
                } else {
                    r.label.clone()
                };
                let mut text = egui::RichText::new(label);
                if hidden {
                    text = text.color(ui.visuals().weak_text_color());
                }
                let sel = elements.iter().any(|e| selected.contains(e));
                let clicked = ui.selectable_label(sel, text).clicked();
                if clicked {
                    let es = elements.clone();
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.select_board_elements(board, &es)
                    }));
                }
                // The quick actions: shown always when on, else under the mouse.
                let hovered = ui.rect_contains_pointer(ui.max_rect());
                for (key, on, off) in [
                    (hd::HIDDEN_KEY, "Show", "Hide"),
                    (hd::UNSELECTABLE_KEY, "Selectable", "Not selectable"),
                    (hd::HIGHLIGHTED_KEY, "Remove highlight", "Highlight"),
                ] {
                    let active = hb::all(doc, &elements, key);
                    if (active || hovered)
                        && ui
                            .small_button(i.tr(if active { on } else { off }))
                            .clicked()
                    {
                        let es = elements.clone();
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.set_board_state(&es, key, !active)
                        }));
                    }
                }
            });
            resp.response.context_menu(|ui| {
                let menu = |ui: &mut egui::Ui, label: &str| ui.button(i.tr(label)).clicked();
                let es = elements.clone();
                if menu(ui, "Zoom to") {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.zoom_to_board_elements(board, &es)
                    }));
                    ui.close();
                }
                for (label, key, on) in [
                    ("Show", hd::HIDDEN_KEY, false),
                    ("Hide", hd::HIDDEN_KEY, true),
                    ("Highlight permanently", hd::HIGHLIGHTED_KEY, true),
                    ("Remove permanent highlight", hd::HIGHLIGHTED_KEY, false),
                ] {
                    if menu(ui, label) {
                        let es = elements.clone();
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.set_board_state(&es, key, on)
                        }));
                        ui.close();
                    }
                }
                if menu(ui, "Hide all but selected") {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.board_hide_all_but_selected(board)
                    }));
                    ui.close();
                }
                if menu(ui, "Show all") {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.board_clear_state(board, hd::HIDDEN_KEY)
                    }));
                    ui.close();
                }
                if menu(ui, "Remove all permanent highlights") {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.board_clear_state(board, hd::HIGHLIGHTED_KEY)
                    }));
                    ui.close();
                }
                if menu(ui, "Expand all") {
                    collapsed.clear();
                    ui.close();
                }
                if menu(ui, "Collapse all") {
                    collapsed.extend(groups.iter().map(|g| g.label.to_string()));
                    ui.close();
                }
                if let Some(src) = r.source.filter(|s| *s != board)
                    && menu(ui, "Go to source")
                {
                    asks.push(Box::new(move |s: &mut AppState| s.board_go_to_source(src)));
                    ui.close();
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tree_hides_selects_zooms_and_goes_to_source() {
        // T10.61 AC: hiding greys the node and drops the element from the selection; Go to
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
        assert!(s.element_selection.ids.is_empty());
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
    fn a_fan_point_is_added_and_its_span_sets_its_spacing() {
        // T10.64 AC: changing the wire span recomputes the spacing; the fan is redrawn.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, board) = crate::harness_nailboard_ui::tests::with_nailboard(tmp.path());
        let page = s.board_page(board).unwrap();
        let doc = s.project_doc().unwrap();
        let cp = *bb::positions_on_page(doc, page).keys().next().unwrap();
        s.board_bound(board, "Add fan point", |d, page| {
            bb::add_fan(d, board, page, cp, 3, 10.0)
        })
        .unwrap();
        let f = bb::fans(s.project_doc().unwrap(), board)[0].id;
        s.set_fan(board, f, |o| bb::set_span(o, 30.0)).unwrap();
        let doc = s.project_doc().unwrap();
        assert_eq!(bb::fan_values(doc.get(f).unwrap()), (3, 30.0, 15.0));
        let key = f.0.to_string();
        let lines = seized_core::graphics::elements(doc, page)
            .into_iter()
            .filter(|e| e.text(nb::OF_KEY) == key)
            .count();
        assert_eq!(lines, 3);
    }

    #[test]
    fn moving_the_harness_redraws_the_board_at_once() {
        // T10.65: a segment edit is stored and the board derived again in the same command.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, board) = crate::harness_nailboard_ui::tests::with_nailboard(tmp.path());
        let page = s.board_page(board).unwrap();
        let before = bb::positions_on_page(s.project_doc().unwrap(), page);
        let (cp, at) = before.iter().next().map(|(k, v)| (*k, *v)).unwrap();
        s.board_segments(board, "Move harness", |_, n| {
            Ok(bs::move_part(n, cp, [0.0, 40.0]))
        })
        .unwrap();
        let after = bb::positions_on_page(s.project_doc().unwrap(), page);
        assert!(after[&cp].approx_eq(seized_geom::Point::new(at.x, at.y + 40.0)));
        let doc = s.project_doc().unwrap();
        assert!(
            !nb::outdated(doc, doc.get(board).unwrap()),
            "the board's own edits"
        );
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
            assert_eq!(btab::hidden(g), ["variant"]);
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
            notes: Some((
                file.display().to_string(),
                std::fs::read_to_string(&file).unwrap(),
                ';',
            )),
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
        let w = s.nailboard_wizard_from_open().unwrap();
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
