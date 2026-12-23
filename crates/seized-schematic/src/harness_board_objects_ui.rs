//! What the user adds to a harness drawing, in its window (T14.24; spec HDOC-022, HDOC-024,
//! HDOC-029, HDOC-030, HDOC-032, HDOC-035, HDOC-038, HDOC-040, HDOC-043, HDOC-046): the
//! commands that pick on the page, with what they place, and the lists of what is there.

use eframe::egui;
use seized_core::color::Background;
use seized_core::command::Change;
use seized_core::formula::{Formula, Type};
use seized_core::harness_board as hb;
use seized_core::harness_board_annotations::{self as ba, Annotation};
use seized_core::harness_board_bound as bb;
use seized_core::harness_board_dims as bd;
use seized_core::harness_board_fans as bf;
use seized_core::harness_board_layers as bl;
use seized_core::harness_board_points as bp;
use seized_core::harness_board_segments::{self as bs, GapLabel, GridMode};
use seized_core::harness_callout::Style;
use seized_core::harness_display as dc;
use seized_core::harness_display_schema as schema;
use seized_core::harness_doc as hd;
use seized_core::harness_library::ItemType;
use seized_core::harness_nailboard as nb;
use seized_core::harness_spot::Spot;
use seized_core::object::{Document, Object, ObjectId};
use seized_core::value::Value;

use crate::harness_board_sheet_ui as sheet_ui;
use crate::harness_board_tools::{BoardOptions, BoardTool};
use crate::harness_library_ui::Ask;
use crate::i18n::I18n;
use crate::state::AppState;
use crate::tools::Tool;

/// The window's part on `board`: what one frame of it needs.
struct View<'a> {
    state: &'a AppState,
    doc: &'a Document,
    board: &'a Object,
    page: ObjectId,
    i: &'a I18n,
    bg: Background,
    cable: bool,
    running: Option<&'a BoardTool>,
    has_selection: bool,
}

/// The sections of the Nailboard window about what is on the drawing.
pub fn sections(
    ui: &mut egui::Ui,
    state: &AppState,
    doc: &Document,
    board: &Object,
    bg: Background,
    o: &mut BoardOptions,
    asks: &mut Vec<Ask>,
) {
    let Some(page) = ObjectId::parse(board.text(nb::PAGE_KEY)) else {
        return;
    };
    let v = View {
        state,
        doc,
        board,
        page,
        i: &state.i18n,
        bg,
        cable: nb::is_cable_drawing(board),
        running: match &state.tools.active {
            Tool::Harness(t) => Some(t),
            _ => None,
        },
        has_selection: !state.element_selection.ids.is_empty(),
    };
    let mut section = |title: &str, add: &mut dyn FnMut(&mut egui::Ui, &mut Vec<Ask>)| {
        egui::CollapsingHeader::new(v.i.tr(title))
            .id_salt(("harness_board_objects", title.to_string()))
            .show(ui, |ui| add(ui, asks));
    };
    section("Points, nails and symbols", &mut |ui, a| {
        points(ui, &v, o, a)
    });
    if !v.cable {
        section("Fan points", &mut |ui, a| fans(ui, &v, a));
    }
    section("Segments", &mut |ui, a| segments(ui, &v, o, a));
    section("Dimensions and spider diagrams", &mut |ui, a| {
        dimensions(ui, &v, a)
    });
    section("Annotations", &mut |ui, a| annotations(ui, &v, o, a));
}

/// The button of command `t`: pressed while the command runs, and ending it then.
fn command(ui: &mut egui::Ui, v: &View<'_>, t: BoardTool, enabled: bool, asks: &mut Vec<Ask>) {
    let on = v.running.is_some_and(|r| r.fresh() == t.fresh());
    let b = egui::Button::selectable(on, v.i.tr(t.label())).frame(true);
    let r = ui
        .add_enabled(enabled, b)
        .on_hover_text(v.i.tr("Picks on the drawing's page; Esc ends it"));
    if r.clicked() {
        asks.push(Box::new(move |s: &mut AppState| {
            if on {
                s.tools.cancel();
                return Ok(());
            }
            s.start_board_tool(t)
        }));
    }
}

/// A labelled number.
fn number(
    ui: &mut egui::Ui,
    i: &I18n,
    label: &str,
    x: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    suffix: &str,
) -> bool {
    let l = ui.label(i.tr(label));
    ui.add(egui::DragValue::new(x).range(range).suffix(suffix))
        .labelled_by(l.id)
        .changed()
}

/// A labelled choice from `all`, each a stored text that is also its name.
fn choice(ui: &mut egui::Ui, i: &I18n, label: &str, all: &[&str], x: &mut String) -> bool {
    let l = ui.label(i.tr(label));
    let before = x.clone();
    egui::ComboBox::from_id_salt(("harness_board_choice", label.to_string()))
        .selected_text(i.tr(x))
        .show_ui(ui, |ui| {
            for c in all {
                ui.selectable_value(x, (*c).to_string(), i.tr(c));
            }
        })
        .response
        .labelled_by(l.id);
    *x != before
}

fn step(
    asks: &mut Vec<Ask>,
    board: ObjectId,
    label: &'static str,
    f: impl FnOnce(&Document, &Object) -> Result<Vec<Change>, String> + 'static,
) {
    asks.push(Box::new(move |s: &mut AppState| {
        s.board_step(board, label, f)
    }));
}

/// HDOC-024, HDOC-029, HDOC-030: binding, the user's points, nails and symbols.
fn points(ui: &mut egui::Ui, v: &View<'_>, o: &mut BoardOptions, asks: &mut Vec<Ask>) {
    let (i, board) = (v.i, v.board.id);
    ui.horizontal_wrapped(|ui| {
        command(ui, v, BoardTool::Bind, v.has_selection, asks);
        if ui
            .add_enabled(
                v.has_selection,
                egui::Button::new(i.tr("Remove from harness")),
            )
            .clicked()
        {
            asks.push(Box::new(move |s: &mut AppState| {
                let es: Vec<ObjectId> = s.element_selection.ids.iter().copied().collect();
                s.board_bound(board, "Remove from harness", |d, _| Ok(bb::unbind(d, &es)))
            }));
        }
        command(ui, v, BoardTool::UserPoint, true, asks);
    });
    for p in bp::all(v.doc, board) {
        let id = p.id;
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Control point"));
            let mut name = p.text(hd::NAME_KEY).to_string();
            if crate::widgets::kept(ui, id, &mut name, |ui, t| {
                ui.add(egui::TextEdit::singleline(t).desired_width(90.0))
                    .labelled_by(l.id)
            }) {
                step(asks, board, "Rename", move |_, _| {
                    let name = Value::Text(name.trim().into());
                    Ok(vec![Change::set(id, hd::NAME_KEY, name)])
                });
            }
            if ui.small_button(i.tr("Remove")).clicked() {
                step(asks, board, "Remove control point", move |_, _| {
                    Ok(vec![Change::Remove(id)])
                });
            }
        });
    }
    if !v.cable {
        ui.horizontal_wrapped(|ui| {
            command(ui, v, BoardTool::Nail { on: None }, true, asks);
            number(
                ui,
                i,
                "Nail offset",
                &mut o.nail_offset,
                0.0..=1000.0,
                " mm",
            );
            number(ui, i, "Size", &mut o.nail_size, 0.1..=1000.0, " mm");
        });
    }
    ui.horizontal_wrapped(|ui| {
        let l = ui.label(i.tr("Part number"));
        ui.add(egui::TextEdit::singleline(&mut o.part).desired_width(120.0))
            .labelled_by(l.id);
        ui.checkbox(&mut o.bind_part, i.tr("At a control point"));
        // HDOC-029: any part by its number, or a symbol of the library from the list.
        egui::ComboBox::from_id_salt("harness_board_symbols")
            .selected_text(i.tr("2D symbols"))
            .show_ui(ui, |ui| {
                for t in [ItemType::Symbol2d, ItemType::Nail] {
                    for x in sheet_ui::items(v.state, t) {
                        if ui.button(sheet_ui::label(&x)).clicked() {
                            o.part = x.0;
                        }
                    }
                }
            });
        let bind = o.bind_part;
        let number = o.part.trim().to_string();
        let running = matches!(v.running, Some(BoardTool::PartSymbol { .. }));
        let b = egui::Button::selectable(running, i.tr("Place part symbol")).frame(true);
        if ui.add_enabled(!number.is_empty(), b).clicked() {
            asks.push(Box::new(move |s: &mut AppState| {
                if running {
                    s.tools.cancel();
                    return Ok(());
                }
                let part = s.bring_harness_item(&(number, String::new()))?;
                s.start_board_tool(BoardTool::PartSymbol {
                    part,
                    bind,
                    on: None,
                })
            }));
        }
    });
    ui.horizontal_wrapped(|ui| {
        command(ui, v, BoardTool::EntitySymbol { of: None }, true, asks);
        // An object with several symbols: which one hangs on the mouse.
        if let Some(BoardTool::EntitySymbol { of: Some(of) }) = v.running
            && let Some(e) = v.doc.get(*of)
        {
            let all = bb::entity_symbols(v.doc, e);
            if all.len() > 1 {
                let l = ui.label(i.tr("Symbol"));
                let k = o.entity_symbol.min(all.len() - 1);
                egui::ComboBox::from_id_salt("harness_entity_symbol")
                    .selected_text(&all[k].0)
                    .show_ui(ui, |ui| {
                        for (k, (name, _)) in all.iter().enumerate() {
                            ui.selectable_value(&mut o.entity_symbol, k, name);
                        }
                    })
                    .response
                    .labelled_by(l.id);
            }
        }
    });
}

/// HDOC-040: the fan points with their properties.
fn fans(ui: &mut egui::Ui, v: &View<'_>, asks: &mut Vec<Ask>) {
    let (i, board, page) = (v.i, v.board.id, v.page);
    command(ui, v, BoardTool::Fan, true, asks);
    let all = bf::all(v.doc, board);
    if all.is_empty() {
        return;
    }
    let l = nb::layout(v.doc, v.board);
    let set = dc::active(v.doc, v.board);
    for f in all {
        let id = f.id;
        let count = bf::wires(&l, f).len();
        let at = Spot::parse(f.text(bf::AT_KEY)).map(|s| bb::point_label(v.doc, s));
        let own = f.text(hd::NAME_KEY);
        let title = if own.is_empty() {
            at.unwrap_or_default()
        } else {
            own.to_string()
        };
        egui::CollapsingHeader::new(format!("{title} ({count})"))
            .id_salt(("harness_fan", id))
            .show(ui, |ui| {
                let mut out: Vec<Change> = Vec::new();
                egui::Grid::new(("harness_fan_grid", id)).show(ui, |ui| {
                    let l = ui.label(i.tr("Name"));
                    let mut name = own.to_string();
                    if crate::widgets::kept(ui, (id, "name"), &mut name, |ui, t| {
                        ui.add(egui::TextEdit::singleline(t).desired_width(120.0))
                            .labelled_by(l.id)
                    }) {
                        let name = Value::Text(name.trim().into());
                        out.push(Change::set(id, hd::NAME_KEY, name));
                    }
                    ui.end_row();
                    ui.label("");
                    let mut fan_in = f.text(bf::MODE_KEY) == "fan_in";
                    if ui.checkbox(&mut fan_in, i.tr("Fan in")).changed() {
                        let mode = if fan_in { "fan_in" } else { "fan_out" };
                        out.push(Change::set(id, bf::MODE_KEY, Value::Text(mode.into())));
                    }
                    ui.end_row();
                    let mut span = bf::span(f);
                    if number(ui, i, "Wire span", &mut span, 0.0..=1000.0, " mm") {
                        out.push(Change::set(id, bf::SPAN_KEY, Value::Dec(span)));
                    }
                    ui.end_row();
                    let mut spacing = bf::spacing(count, bf::span(f));
                    if number(ui, i, "Wire spacing", &mut spacing, 0.0..=1000.0, " mm") && count > 1
                    {
                        out.push(bf::set_spacing(id, count, spacing));
                    }
                    ui.end_row();
                    let mut turn = f
                        .get(bf::DIRECTION_KEY)
                        .and_then(Value::as_dec)
                        .unwrap_or(0.0);
                    if number(ui, i, "Direction", &mut turn, -360.0..=360.0, " °") {
                        out.push(Change::set(id, bf::DIRECTION_KEY, Value::Dec(turn)));
                    }
                    ui.end_row();
                    let before = bf::Notes::of(f, &set);
                    let mut n = before.clone();
                    notes(ui, i, id, &mut n);
                    if n != before {
                        out.push(Change::set(id, bf::NOTES_KEY, n.value()));
                    }
                });
                if !out.is_empty() {
                    step(asks, board, "Fan point", move |_, _| Ok(out));
                }
                if ui.small_button(i.tr("Remove fan point")).clicked() {
                    step(asks, board, "Remove fan point", move |d, _| {
                        Ok(hb::remove_own(d, page, id))
                    });
                }
            });
    }
}

/// What a fan point writes at its pins.
fn notes(ui: &mut egui::Ui, i: &I18n, id: ObjectId, n: &mut bf::Notes) {
    let kinds = |key: &str| -> Vec<&'static str> {
        schema::def(key)
            .map(|d| d.choices.clone())
            .unwrap_or_default()
    };
    let check = |ui: &mut egui::Ui, on: &mut bool, label: &str| {
        ui.label("");
        ui.checkbox(on, i.tr(label));
        ui.end_row();
    };
    check(ui, &mut n.pins, "Pin notes");
    if n.pins {
        choice(ui, i, "Note type", &kinds("fan_point.note"), &mut n.note);
        ui.end_row();
        choice(ui, i, "Note alignment", &schema::ALIGNMENTS, &mut n.align);
        ui.end_row();
        check(ui, &mut n.align_text, "Align texts below each other");
    }
    check(ui, &mut n.inner, "Inner pin notes");
    if n.inner {
        let all = kinds("fan_point.inner_note");
        choice(ui, i, "Inner note type", &all, &mut n.inner_note);
        ui.end_row();
        let l = ui.label(i.tr("Inner note prefix"));
        crate::widgets::kept(ui, (id, "prefix"), &mut n.inner_prefix, |ui, t| {
            ui.add(egui::TextEdit::singleline(t).desired_width(80.0))
                .labelled_by(l.id)
        });
        ui.end_row();
        let all = &schema::ALIGNMENTS;
        choice(ui, i, "Inner note alignment", all, &mut n.inner_align);
        ui.end_row();
        let offset = &mut n.inner_offset;
        number(ui, i, "Inner note offset", offset, 0.0..=100.0, " mm");
        ui.end_row();
    }
    check(ui, &mut n.show_units, "Show units");
    check(
        ui,
        &mut n.structureless,
        "Structureless reference designation",
    );
}

/// HDOC-038, HDOC-043, HDOC-046: moving, shrinking and checking.
fn segments(ui: &mut egui::Ui, v: &View<'_>, o: &mut BoardOptions, asks: &mut Vec<Ask>) {
    let (i, board) = (v.i, v.board.id);
    if v.cable {
        // Its lengths are not to scale: a segment's end is dragged, a unit moved.
        command(ui, v, BoardTool::MovePart { from: None }, true, asks);
        return;
    }
    let mut check = bs::checking(v.board);
    if ui
        .checkbox(&mut check, i.tr("Check bending radii"))
        .changed()
    {
        step(asks, board, "Check bending radii", move |_, n| {
            Ok(vec![Change::set(n.id, bs::CHECK_KEY, Value::Bool(check))])
        });
    }
    ui.horizontal_wrapped(|ui| {
        command(ui, v, BoardTool::MoveSegment { far: None }, true, asks);
        command(ui, v, BoardTool::MovePart { from: None }, true, asks);
    });
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Rotation grid"));
        let mode = GridMode::of(v.board);
        egui::ComboBox::from_id_salt("harness_board_grid")
            .selected_text(i.tr(mode.label()))
            .show_ui(ui, |ui| {
                for m in GridMode::ALL {
                    if ui.selectable_label(m == mode, i.tr(m.label())).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.board_layers("Rotation grid", |_| {
                                let m = Value::Text(m.label().into());
                                Ok(vec![Change::set(board, bl::ROTATION_MODE_KEY, m)])
                            })
                        }));
                    }
                }
            })
            .response
            .labelled_by(l.id);
    });
    ui.separator();
    ui.horizontal_wrapped(|ui| {
        command(ui, v, BoardTool::Shrink { a: None, b: None }, true, asks);
        number(ui, i, "Gap length", &mut o.gap, 0.0..=100_000.0, " mm");
        gap_label(ui, i, "new", &mut o.gap_label);
    });
    for (k, s) in bs::Adjust::of(v.board).shrinks.iter().enumerate() {
        let before = s.clone();
        let mut s = s.clone();
        ui.horizontal_wrapped(|ui| {
            ui.label(format!(
                "{} – {}",
                bb::point_label(v.doc, s.a),
                bb::point_label(v.doc, s.b)
            ));
            let range = -100_000.0..=100_000.0;
            number(ui, i, "Shrinking", &mut s.shrinking, range, " mm");
            if s.shrinking > 0.0 {
                number(ui, i, "Gap length", &mut s.gap, 0.0..=100_000.0, " mm");
                gap_label(ui, i, &format!("gap {k}"), &mut s.label);
            }
            if ui.small_button(i.tr("Delete gap")).clicked() {
                let (a, b) = (s.a, s.b);
                step(asks, board, "Delete gap", move |_, n| {
                    Ok(bs::unshrink(n, a, b))
                });
            }
        });
        if s != before {
            asks.push(Box::new(move |st: &mut AppState| {
                let most = st.lengthening_limit();
                st.board_step(board, "Shrink segment", |d, n| bs::shrink(d, n, s, most))
            }));
        }
    }
}

/// What a gap says of itself.
fn gap_label(ui: &mut egui::Ui, i: &I18n, salt: &str, g: &mut GapLabel) {
    let l = ui.label(i.tr("Gap label"));
    egui::ComboBox::from_id_salt(("harness_gap_label", salt.to_string()))
        .selected_text(i.tr(g.label()))
        .show_ui(ui, |ui| {
            for x in GapLabel::ALL {
                ui.selectable_value(g, x, i.tr(x.label()));
            }
        })
        .response
        .labelled_by(l.id);
}

/// HDOC-032, HDOC-035: dimensions and the spider diagrams with their legs.
fn dimensions(ui: &mut egui::Ui, v: &View<'_>, asks: &mut Vec<Ask>) {
    let (i, board, page) = (v.i, v.board.id, v.page);
    ui.horizontal_wrapped(|ui| {
        for inner in [true, false] {
            if inner && v.cable {
                continue;
            }
            let (a, b) = (None, None);
            command(ui, v, BoardTool::Dimension { inner, a, b }, true, asks);
        }
        command(ui, v, BoardTool::Spider { of: None }, true, asks);
    });
    let set = dc::active(v.doc, v.board);
    for sp in bd::spiders(v.doc, board) {
        let sid = sp.id;
        let name = |id: ObjectId| v.doc.get(id).map_or("", |c| c.text(hd::NAME_KEY));
        let of = ObjectId::parse(sp.text(bd::SPIDER_OF_KEY)).map_or("", name);
        egui::CollapsingHeader::new(format!("{} {of}", i.tr("Spider diagram")))
            .id_salt(("harness_spider", sid))
            .show(ui, |ui| {
                egui::Grid::new(("harness_spider_grid", sid)).show(ui, |ui| {
                    let mut leg = sp
                        .get(bd::SPIDER_LEG_KEY)
                        .and_then(Value::as_dec)
                        .unwrap_or(bd::LEG_LENGTH);
                    if number(ui, i, "Leg length", &mut leg, 1.0..=1000.0, " mm") {
                        step(asks, board, "Leg length", move |_, _| {
                            let leg = Value::Dec(leg);
                            Ok(vec![Change::set(sid, bd::SPIDER_LEG_KEY, leg)])
                        });
                    }
                    ui.end_row();
                    for (w, _, mut text) in bd::legs(v.doc, sp, &set) {
                        let l = ui.label(name(w));
                        if crate::widgets::kept(ui, (sid, w), &mut text, |ui, t| {
                            ui.add(egui::TextEdit::singleline(t).desired_width(120.0))
                                .labelled_by(l.id)
                        }) {
                            step(asks, board, "Leg text", move |d, _| {
                                let o = d.get(sid).ok_or("The spider diagram is gone")?;
                                Ok(vec![bd::set_leg_text(o, w, &text)])
                            });
                        }
                        ui.end_row();
                    }
                });
                if ui.small_button(i.tr("Remove spider diagram")).clicked() {
                    step(asks, board, "Remove spider diagram", move |d, _| {
                        Ok(hb::remove_own(d, page, sid))
                    });
                }
            });
    }
}

/// HDOC-022: the next annotation and those there.
fn annotations(ui: &mut egui::Ui, v: &View<'_>, o: &mut BoardOptions, asks: &mut Vec<Ask>) {
    let (i, board, page) = (v.i, v.board.id, v.page);
    let set = dc::active(v.doc, v.board);
    annotation(ui, v, "new", &set, &mut o.annotation);
    command(
        ui,
        v,
        BoardTool::Annotation { at: None, on: None },
        true,
        asks,
    );
    for a in ba::all(v.doc, board) {
        let id = a.id;
        let before = Annotation::of(a);
        let mut x = before.clone();
        let title = x.text.lines().next().unwrap_or("").to_string();
        let title = match &x.formula {
            Some(f) => f.describe(),
            None => title,
        };
        egui::CollapsingHeader::new(title)
            .id_salt(("harness_annotation", id))
            .show(ui, |ui| {
                annotation(ui, v, &id.to_string(), &set, &mut x);
                if ui.small_button(i.tr("Remove")).clicked() {
                    step(asks, board, "Remove annotation", move |d, _| {
                        Ok(hb::remove_own(d, page, id))
                    });
                }
            });
        if x != before {
            step(asks, board, "Annotation", move |_, _| Ok(vec![x.store(id)]));
        }
    }
}

/// An annotation's text or formula, and its look.
fn annotation(
    ui: &mut egui::Ui,
    v: &View<'_>,
    salt: &str,
    set: &dc::DisplaySet,
    a: &mut Annotation,
) {
    let i = v.i;
    let pending = egui::Id::unique(("harness_annotation_formula", salt.to_string()));
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Text"));
        match &a.formula {
            Some(f) => {
                ui.label(f.describe());
            }
            None => {
                crate::widgets::kept(ui, (salt, "text"), &mut a.text, |ui, t| {
                    ui.add(
                        crate::widgets::multiline(t)
                            .desired_width(180.0)
                            .desired_rows(1),
                    )
                    .labelled_by(l.id)
                });
            }
        }
        if ui.small_button(i.tr("Formula…")).clicked() {
            let f = a.formula.clone().unwrap_or_default();
            ui.data_mut(|d| d.insert_temp(pending, f));
        }
        if a.formula.is_some() && ui.small_button(i.tr("Clear")).clicked() {
            a.formula = None;
        }
    });
    if let Some(mut f) = ui.data(|d| d.get_temp::<Formula>(pending)) {
        let done = crate::formula_ui::editor(ui, i, v.doc, &mut f, Type::Text);
        match done {
            Some(ok) => {
                ui.data_mut(|d| d.remove::<Formula>(pending));
                if ok {
                    a.formula = Some(f);
                }
            }
            None => ui.data_mut(|d| {
                d.insert_temp(pending, f);
            }),
        }
    }
    let mut own = a.style.is_some();
    if ui.checkbox(&mut own, i.tr("Own look")).changed() {
        a.style = own.then(|| Style::of(set, "annotation"));
    }
    if let Some(s) = &mut a.style {
        egui::Grid::new(("harness_annotation_style", salt.to_string()))
            .show(ui, |ui| style(ui, i, v.bg, s));
    }
}

/// The look of a text in a box with a pointer.
fn style(ui: &mut egui::Ui, i: &I18n, bg: Background, s: &mut Style) {
    let mut line = seized_core::harness_table::LineStyle {
        line_type: s.line_type,
        thickness: s.thickness,
        color: s.color,
    };
    if crate::harness_table_ui::line_style(ui, i, bg, "Lines", &mut line) {
        (s.line_type, s.thickness, s.color) = (line.line_type, line.thickness, line.color);
    }
    let mut text = seized_core::harness_table::TextStyle {
        font: s.font,
        size: s.size,
        color: s.text_color,
    };
    if crate::harness_table_ui::text_style(ui, i, bg, "Font", &mut text) {
        (s.font, s.size, s.text_color) = (text.font, text.size, text.color);
    }
    number(ui, i, "Text angle", &mut s.angle, -360.0..=360.0, " °");
    ui.end_row();
    let mut boxed = s.shape.clone().unwrap_or_else(|| "None".into());
    let all: Vec<&str> = ["None"].into_iter().chain(schema::BOXES).collect();
    if choice(ui, i, "Text box", &all, &mut boxed) {
        s.shape = (boxed != "None").then_some(boxed);
    }
    ui.end_row();
    choice(ui, i, "Pointer", &schema::POINTERS, &mut s.pointer);
    number(ui, i, "Size", &mut s.pointer_size, 0.0..=100.0, " mm");
    ui.end_row();
}
