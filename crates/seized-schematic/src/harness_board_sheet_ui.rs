//! Borders and headers of the library on a nailboard or cable drawing, and the drawing's
//! templates (T14.24, ADR-0285; spec HDOC-009, HDOC-033, HDOC-075).

use eframe::egui;
use seized_core::harness_board as hb;
use seized_core::harness_board_sheet::{self as sheet, Lies};
use seized_core::harness_board_template::{self as tpl, Part};
use seized_core::harness_doc as hd;
use seized_core::harness_library::{self as hl, ItemType};
use seized_core::object::{Document, Object, ObjectId};
use seized_core::parts;

use crate::harness_board_tools::BoardTool;
use crate::harness_library_ui::Ask;
use crate::i18n::I18n;
use crate::picker::FileKind;
use crate::state::AppState;

/// The number and variant of a library item.
type Item = (String, String);

/// The items of type `t` that can be placed: the project's own and the open library's.
pub fn items(state: &AppState, t: ItemType) -> Vec<Item> {
    let of = |doc: Option<&Document>| -> Vec<Item> {
        let Some(doc) = doc else { return Vec::new() };
        doc.of_class(parts::CLASS)
            .filter(|p| hl::item_type(p) == Some(t))
            .map(|p| {
                let text = |k| p.text(k).to_string();
                (text(parts::NUMBER_KEY), text(parts::VARIANT_KEY))
            })
            .collect()
    };
    let mut all = of(state.project_doc().ok());
    all.extend(of(state.library_doc().ok()));
    all.sort();
    all.dedup();
    all
}

pub fn label((number, variant): &Item) -> String {
    if variant.is_empty() {
        number.clone()
    } else {
        format!("{number} ({variant})")
    }
}

impl AppState {
    /// Library item `item` in the project, taken from the open library when it is new.
    pub fn bring_harness_item(&mut self, item: &Item) -> Result<ObjectId, String> {
        let find = |s: &AppState| {
            let doc = s.project_doc().ok()?;
            seized_core::part_reference::stored(doc, &item.0, &item.1).map(|p| p.id)
        };
        if let Some(id) = find(self) {
            return Ok(id);
        }
        let changes = seized_core::part_reference::store_parts(
            self.project_doc()?,
            self.library_doc()?,
            std::slice::from_ref(item),
        )?;
        self.harness_project_commit("Store part", changes)?;
        find(self).ok_or_else(|| "The library has no such item".into())
    }

    /// Starts placing border or header `item` by its lower left corner.
    pub fn start_board_sheet(&mut self, item: &Item) -> Result<(), String> {
        let part = self.bring_harness_item(item)?;
        self.start_board_tool(BoardTool::Sheet {
            part,
            lies: Lies::default(),
        })
    }

    /// Fit to background (HDOC-033, HDOC-048): what the borders cover, else the sheet.
    pub fn fit_board_background(&mut self, board: ObjectId) -> Result<(), String> {
        let page = self.board_page(board)?;
        match sheet::background(self.project_doc()?, board) {
            Some(r) => self.zoom_request = Some((page, r.min, r.max)),
            None => self.canvas.request_fit(),
        }
        Ok(())
    }
}

/// The *Borders and headers* section.
pub fn section(
    ui: &mut egui::Ui,
    state: &AppState,
    doc: &Document,
    board: &Object,
    asks: &mut Vec<Ask>,
) {
    let i = &state.i18n;
    let b = board.id;
    for (t, title, place) in [
        (ItemType::DrawingBorder, "Drawing border", "Place border"),
        (ItemType::DrawingHeader, "Drawing header", "Place header"),
    ] {
        let id = ui.scope_id().with(("harness_board_sheet", title));
        let mut chosen: Item = ui.data(|d| d.get_temp(id)).unwrap_or_default();
        ui.horizontal(|ui| {
            let l = ui.label(i.tr(title));
            egui::ComboBox::from_id_salt(title)
                .selected_text(label(&chosen))
                .show_ui(ui, |ui| {
                    let all = items(state, t);
                    if all.is_empty() {
                        ui.weak(i.tr("Neither the project nor the open library has one"));
                    }
                    for x in all {
                        let name = label(&x);
                        ui.selectable_value(&mut chosen, x, name);
                    }
                })
                .response
                .labelled_by(l.id);
            let can = !chosen.0.is_empty();
            if ui
                .add_enabled(can, egui::Button::new(i.tr(place)))
                .clicked()
            {
                let item = chosen.clone();
                asks.push(Box::new(move |s: &mut AppState| s.start_board_sheet(&item)));
            }
        });
        ui.data_mut(|d| d.insert_temp(id, chosen));
    }
    let format = state.display_format();
    for o in sheet::of_board(doc, b) {
        let id = o.id;
        let name = label(&(
            o.text(hd::PART_KEY).to_string(),
            o.text(hd::VARIANT_KEY).to_string(),
        ));
        egui::CollapsingHeader::new(name)
            .id_salt(("harness_board_sheet_item", id))
            .show(ui, |ui| placed(ui, i, doc, board, o, &format, asks));
    }
}

/// One border or header: its place, scale and fields.
fn placed(
    ui: &mut egui::Ui,
    i: &I18n,
    doc: &Document,
    board: &Object,
    o: &Object,
    format: &seized_core::value::DisplayFormat,
    asks: &mut Vec<Ask>,
) {
    let (b, id) = (board.id, o.id);
    let now = Lies::of(o);
    let mut l = now.clone();
    ui.horizontal(|ui| {
        for (label, v, range, unit) in [
            ("X", &mut l.at.0, -1e6..=1e6, " mm"),
            ("Y", &mut l.at.1, -1e6..=1e6, " mm"),
            ("Scale", &mut l.scale, 0.001..=1000.0, ""),
        ] {
            let name = ui.label(i.tr(label));
            // As text, so that it is one step when the field is left.
            let mut typed = format!("{v:.3}");
            if crate::widgets::kept(ui, (id, label), &mut typed, |ui, t| {
                ui.add(egui::TextEdit::singleline(t).desired_width(60.0))
                    .labelled_by(name.id)
            }) && let Ok(n) = typed.trim().replace(',', ".").parse::<f64>()
                && range.contains(&n)
            {
                *v = n;
            }
            ui.label(unit);
        }
    });
    if l != now {
        asks.push(Box::new(move |s: &mut AppState| {
            s.board_step(b, "Borders and headers", |_, _| {
                sheet::set(id, &l).map(|c| vec![c])
            })
        }));
    }
    let fields = sheet::fields(doc, board, o, format);
    if !fields.is_empty() {
        egui::Grid::new(("harness_board_sheet_fields", id)).show(ui, |ui| {
            for (n, f) in fields.into_iter().enumerate() {
                let title = format!("{} {}", i.tr("Field"), n + 1);
                let name = ui.label(title);
                let set = |asks: &mut Vec<Ask>, value: Option<String>| {
                    let field = f.id.clone();
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.board_step(b, "Lock value", |d, _| {
                            let o = d.get(id).ok_or("The header is gone")?;
                            Ok(vec![sheet::set_field(o, &field, value.as_deref())])
                        })
                    }));
                };
                let mut value = f.value.clone();
                if f.locked {
                    ui.add_enabled(false, egui::TextEdit::singleline(&mut value))
                        .labelled_by(name.id);
                } else if crate::widgets::kept_line(ui, (id, n), &name, &mut value) {
                    set(asks, Some(value));
                }
                let mut locked = f.locked;
                if ui
                    .checkbox(&mut locked, i.tr("Lock value"))
                    .on_hover_text(i.tr("Locked, the field shows what the library's header says"))
                    .changed()
                {
                    set(asks, (!locked).then(|| f.value.clone()));
                }
                ui.end_row();
            }
        });
    }
    if ui.button(i.tr("Remove")).clicked() {
        asks.push(Box::new(move |s: &mut AppState| {
            let page = s.board_page(b)?;
            s.board_step(b, "Delete elements", |d, _| Ok(hb::remove_own(d, page, id)))
        }));
    }
}

/// The *Template* section (HDOC-009, HDOC-075): what templates of this drawing keep, saving
/// one and applying one.
pub fn template(ui: &mut egui::Ui, i: &I18n, board: &Object, asks: &mut Vec<Ask>) {
    let b = board.id;
    ui.label(i.tr("A template of this drawing keeps"));
    for p in Part::ALL {
        let mut on = p.kept(board);
        if ui.checkbox(&mut on, i.tr(p.label())).changed() {
            asks.push(Box::new(move |s: &mut AppState| {
                s.board_tables(b, "Template", |_, o| Ok(vec![tpl::keep(o, p, on)]))
            }));
        }
    }
    ui.horizontal(|ui| {
        if ui.button(i.tr("Save as template…")).clicked() {
            asks.push(Box::new(move |s: &mut AppState| {
                let start = s.harness_dir(seized_core::harness_prefs::TEMPLATES_DIR_SETTING);
                match s
                    .picker
                    .save_file(&start, "template.json", FileKind::HarnessTemplate)
                {
                    Some(f) => s.save_board_template(b, &f),
                    None => Ok(()),
                }
            }));
        }
        if ui.button(i.tr("Apply template…")).clicked() {
            asks.push(Box::new(move |s: &mut AppState| {
                let start = s.harness_dir(seized_core::harness_prefs::TEMPLATES_DIR_SETTING);
                match s.picker.open_file(&start, FileKind::HarnessTemplate) {
                    Some(f) => s.apply_board_template(b, &f),
                    None => Ok(()),
                }
            }));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::Checked;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use seized_core::command::{Change, apply_raw};
    use seized_core::value::Value;

    #[test]
    fn a_header_of_the_project_is_placed_and_a_field_unlocked_in_the_window() {
        // HDOC-033.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, board) = crate::harness_nailboard_ui::tests::with_nailboard(tmp.path());
        // A library item: a rectangle and a field.
        let mut library = Document::new();
        let db = parts::new_database("L");
        let root = db.id;
        library.insert(db);
        let (part, c) = parts::new_part(&library, root, "HEAD", "").unwrap();
        let kind = Value::Text(ItemType::DrawingHeader.key().into());
        apply_raw(&mut library, vec![c, Change::set(part, hl::TYPE_KEY, kind)]);
        let (win, c) = seized_core::harness_window2d::add_window(&library, part);
        let frame =
            seized_geom::Shape::rect(seized_geom::pt(0.0, 0.0), seized_geom::pt(180.0, 40.0));
        let line = seized_core::graphics::new_element(win, frame).1;
        let f = seized_core::formula::Formula {
            steps: vec![seized_core::formula::Step::Text("Fixed".into())],
        };
        let text = seized_core::text::new_text(
            win,
            seized_geom::pt(5.0, 5.0),
            [(seized_core::formula::FORMULA_KEY, f.to_value())],
        )
        .1;
        apply_raw(&mut library, vec![c, line, text]);
        let cs = seized_core::part_reference::store_parts(
            s.project_doc().unwrap(),
            &library,
            &[("HEAD".into(), String::new())],
        )
        .unwrap();
        s.harness_project_commit("part", cs).unwrap();
        assert_eq!(items(&s, ItemType::DrawingHeader).len(), 1);
        s.start_board_sheet(&("HEAD".into(), String::new()))
            .unwrap();
        let page = s.board_page(board).unwrap();
        s.pick_with(page, seized_geom::pt(50.0, -100.0), 1.0, false)
            .unwrap();
        let mut h = Harness::builder().with_size([700.0, 500.0]).build_ui_state(
            move |ui: &mut egui::Ui, s: &mut Checked| {
                let mut asks = Vec::new();
                let doc = s.project_doc().unwrap();
                section(ui, s, doc, doc.get(board).unwrap(), &mut asks);
                for a in asks {
                    a(s).unwrap();
                }
            },
            s,
        );
        h.run();
        h.get_by_label("HEAD").click();
        h.run();
        h.get_by_label("Lock value").click();
        h.run();
        let of = |h: &Harness<'_, Checked>| {
            let doc = h.state().project_doc().unwrap();
            Lies::of(sheet::of_board(doc, board)[0])
        };
        assert_eq!(of(&h).at, (50.0, -100.0));
        assert_eq!(of(&h).own.len(), 1);
        h.get_by_label("Field 1").focus();
        h.run();
        h.get_by_label("Field 1").type_text(" more");
        h.run();
        h.key_press(egui::Key::Enter);
        h.run();
        assert_eq!(of(&h).own[0].1, "Fixed more");
        h.get_by_label("Lock value").click();
        h.run();
        assert!(of(&h).own.is_empty());
        // Without a border the whole sheet is the background.
        h.state_mut().fit_board_background(board).unwrap();
        assert!(h.state().zoom_request.is_none());
        h.get_by_label("Remove").click();
        h.run();
        assert!(sheet::of_board(h.state().project_doc().unwrap(), board).is_empty());
    }
}
