//! Views and highlight colours of a nailboard or cable drawing (T14.24, ADR-0285; spec
//! HDOC-037, HDOC-048, HDOC-072): the zoom commands, the saved views with the highlights
//! they bring back, and the project's highlight colours.

use eframe::egui;
use seized_core::command::Change;
use seized_core::harness_board_looks as looks;
use seized_core::harness_doc as hd;
use seized_core::harness_visibility as vis;
use seized_core::object::{Document, ObjectId};
use seized_core::value::Value;
use seized_geom::{Point, Rect};

use crate::harness_library_ui::Ask;
use crate::i18n::I18n;
use crate::state::AppState;

/// What the section keeps between frames: the names being typed and the new colour.
#[derive(Debug, Clone, PartialEq)]
pub struct ViewsView {
    pub name: String,
    pub color_name: String,
    pub color: [u8; 3],
}

impl Default for ViewsView {
    fn default() -> ViewsView {
        ViewsView {
            name: String::new(),
            color_name: String::new(),
            color: [0xff, 0x80, 0x00],
        }
    }
}

impl AppState {
    /// Save view (HDOC-037): what the editor shows of drawing `board`, as view `name`.
    pub fn save_board_view(&mut self, board: ObjectId, name: &str) -> Result<(), String> {
        let page = self.board_page(board)?;
        let r = self.canvas.visible_mm();
        let p = |q: egui::Pos2| Point::new(f64::from(q.x), f64::from(q.y));
        let area = Rect::from_corners(p(r.min), p(r.max));
        let changes = looks::save_view(self.project_doc()?, board, page, name, area)?;
        self.harness_project_commit("Save view", changes)
    }

    /// Goes to saved view `view` of drawing `board`, with its highlights when it restores
    /// them.
    pub fn go_to_board_view(&mut self, board: ObjectId, view: ObjectId) -> Result<(), String> {
        let page = self.board_page(board)?;
        let doc = self.project_doc()?;
        let v = doc.get(view).ok_or("The view is gone")?;
        let area = looks::area(v).ok_or("The view shows nothing")?;
        let changes = looks::restore(doc, page, v);
        self.zoom_request = Some((page, area.min, area.max));
        if changes.is_empty() {
            return Ok(());
        }
        self.harness_project_commit("Restore highlights", changes)
    }

    /// Fit all (HDOC-048): everything on drawing `board`.
    pub fn fit_board(&mut self, board: ObjectId) -> Result<(), String> {
        let page = self.board_page(board)?;
        let all: Vec<ObjectId> = seized_core::graphics::elements(self.project_doc()?, page)
            .into_iter()
            .filter(|e| !hd::hidden(e))
            .map(|e| e.id)
            .collect();
        self.zoom_to_board_elements(board, &all)
    }

    /// Takes project highlight colour `name` away: what has it falls back to the default.
    pub fn remove_harness_highlight_color(&mut self, name: &str) -> Result<(), String> {
        let c = vis::remove_color(self.project_doc()?, name).ok_or("No project")?;
        self.harness_project_commit("Highlight colour", vec![c])
    }
}

/// The zoom commands and the saved views of drawing `board`.
pub fn section(
    ui: &mut egui::Ui,
    doc: &Document,
    i: &I18n,
    board: ObjectId,
    w: &mut ViewsView,
    asks: &mut Vec<Ask>,
) {
    ui.horizontal_wrapped(|ui| {
        if ui.button(i.tr("Fit all")).clicked() {
            asks.push(Box::new(move |s: &mut AppState| s.fit_board(board)));
        }
        if ui
            .button(i.tr("Fit to background"))
            .on_hover_text(
                i.tr("Shows what the drawing borders cover, or the whole sheet without one"),
            )
            .clicked()
        {
            asks.push(Box::new(move |s: &mut AppState| {
                s.fit_board_background(board)
            }));
        }
        if ui.button(i.tr("Zoom to selection")).clicked() {
            asks.push(Box::new(move |s: &mut AppState| {
                let ids: Vec<ObjectId> = s.element_selection.ids.iter().copied().collect();
                s.zoom_to_board_elements(board, &ids)
            }));
        }
    });
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Name"));
        ui.add(egui::TextEdit::singleline(&mut w.name).desired_width(110.0))
            .labelled_by(l.id);
        let named = !w.name.trim().is_empty();
        if ui
            .add_enabled(named, egui::Button::new(i.tr("Save view")))
            .on_hover_text(i.tr("Keeps the part of the sheet on show and the permanent highlights"))
            .clicked()
        {
            let name = std::mem::take(&mut w.name);
            asks.push(Box::new(move |s: &mut AppState| {
                s.save_board_view(board, &name)
            }));
        }
    });
    for v in looks::views(doc, board) {
        let id = v.id;
        ui.horizontal(|ui| {
            if ui
                .button(v.text(hd::NAME_KEY))
                .on_hover_text(i.tr("Go to"))
                .clicked()
            {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.go_to_board_view(board, id)
                }));
            }
            let mut on = looks::restores(v);
            if ui.checkbox(&mut on, i.tr("Restore highlights")).changed() {
                asks.push(Box::new(move |s: &mut AppState| {
                    let c = Change::set(id, looks::RESTORE_KEY, Value::Bool(on));
                    s.harness_project_commit("Restore highlights", vec![c])
                }));
            }
            if ui.small_button(i.tr("Remove")).clicked() {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.harness_project_commit("Remove view", vec![Change::Remove(id)])
                }));
            }
        });
    }
}

/// The project's highlight colours (HDOC-072): at most 15, each under a name.
pub fn colors(ui: &mut egui::Ui, doc: &Document, i: &I18n, w: &mut ViewsView, asks: &mut Vec<Ask>) {
    let all = vis::colors(doc);
    for (name, [r, g, b]) in &all {
        ui.horizontal(|ui| {
            crate::harness_board_tree_ui::sample(ui, egui::Color32::from_rgb(*r, *g, *b));
            ui.label(name);
            if ui.small_button(i.tr("Remove")).clicked() {
                let name = name.clone();
                asks.push(Box::new(move |s: &mut AppState| {
                    s.remove_harness_highlight_color(&name)
                }));
            }
        });
    }
    if all.len() >= vis::MAX_COLORS {
        ui.weak(i.tr("A project has at most 15 highlight colours"));
        return;
    }
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Colour name"));
        ui.add(egui::TextEdit::singleline(&mut w.color_name).desired_width(90.0))
            .labelled_by(l.id);
        ui.color_edit_button_srgb(&mut w.color)
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, i.tr("Colour")));
        let named = !w.color_name.trim().is_empty();
        if ui
            .add_enabled(named, egui::Button::new(i.tr("Define colour")))
            .clicked()
        {
            let name = std::mem::take(&mut w.color_name);
            let [r, g, b] = w.color;
            asks.push(Box::new(move |s: &mut AppState| {
                s.define_harness_highlight_color(&name, &format!("#{r:02x}{g:02x}{b:02x}"))
            }));
        }
    });
}
