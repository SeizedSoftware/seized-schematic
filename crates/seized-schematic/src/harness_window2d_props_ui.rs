//! The properties beside a library part's 2D window (T14.25, ADR-0160; spec HLIB-059,
//! HLIB-064, HPRT-028, HPRT-039, HPRT-042 to HPRT-044): of what is selected in the drawing
//! or the tree its name and flags, how it is drawn, its geometry, position, rotation and
//! scale; the background, the grid and the connecting point; the grid modes and what the
//! window is the default for.

use eframe::egui;
use seized_core::command::Change;
use seized_core::formula::Opener;
use seized_core::graphics;
use seized_core::harness_points2d as p2;
use seized_core::harness_table as ht;
use seized_core::harness_window2d::{self as w2, GridMode};
use seized_core::object::{Object, ObjectId};
use seized_core::value::Value;
use seized_geom::{Point, Shape, Transform, pt};

use crate::harness_library_ui::Ask;
use crate::harness_window2d_ui::{FormulaEdit, Node, Window2d, num};
use crate::harness_window2d_view_ui::wire_symbol;
use crate::i18n::I18n;
use crate::property_panel::{self as pp, GridDoc};
use crate::state::AppState;
use crate::widgets::{kept, text_field};

/// A named number in a row of a grid; its new value once the field is left.
fn number(ui: &mut egui::Ui, i: &I18n, id: Node, label: &str, v: f64) -> Option<f64> {
    let l = ui.label(i.tr(label)).id;
    let shown = format!("{}", (v * 1e4).round() / 1e4);
    let mut t = shown.clone();
    let left = kept(ui, (id, label), &mut t, |ui, t| {
        ui.add(text_field(t, 90.0)).labelled_by(l)
    });
    ui.end_row();
    left.then(|| num(&t)).flatten()
}

/// The properties, the grid modes and the window's default uses.
pub fn panel(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    w: &mut Window2d,
    asks: &mut Vec<Ask>,
) {
    let first = w.selection.first().copied();
    let window = state.library_doc().ok().and_then(|d| d.get(w.window));
    let Some(window) = window.cloned() else {
        return;
    };
    ui.strong(i.tr("Properties"));
    ui.push_id(first, |ui| match first {
        None | Some(Node::Environment) => {
            ui.weak(i.tr("Select an object to see its properties"));
            pin_settings(state, ui, i, asks);
        }
        Some(Node::Background) => background(ui, i, &window, asks),
        Some(Node::Grid) => grid(ui, i, &window, asks),
        Some(Node::ConnectingPoint) => connecting_point(ui, i, &window, asks),
        Some(Node::Object(id)) => {
            let o = state.library_doc().ok().and_then(|d| d.get(id)).cloned();
            match o {
                Some(o) if o.class == p2::CLASS => point(state, ui, i, &o, asks),
                Some(o) => object(state, ui, i, w, &o, asks),
                None => {}
            }
        }
    });
    formula(state, ui, i, w, asks);
    ui.separator();
    // HLIB-059: the modes stand below the properties.
    let id = window.id;
    let (_, mode) = w2::grid(&window);
    ui.horizontal_wrapped(|ui| {
        for m in GridMode::ALL {
            if ui.selectable_label(m == mode, i.tr(m.label())).clicked() {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.set_window2d(id, w2::GRID_MODE_KEY, Value::Text(m.key().into()))
                }));
            }
        }
    });
    // HPRT-044: which uses this window is the default for; Part > Defaults.
    let uses = state
        .library_doc()
        .map(|d| w2::defaults_of(d, id))
        .unwrap_or_default();
    ui.horizontal_wrapped(|ui| {
        ui.label(i.tr("Default for"));
        for u in w2::Use::ALL {
            if ui
                .selectable_label(uses.contains(&u), i.tr(u.label()))
                .clicked()
            {
                asks.push(Box::new(move |s: &mut AppState| {
                    let c = w2::set_default(s.library_doc()?, id, u)?;
                    s.library_commit("Default window", vec![c])
                }));
            }
        }
    });
}

fn set_number(id: ObjectId, key: &'static str, v: f64) -> Ask {
    Box::new(move |s: &mut AppState| s.set_window2d(id, key, Value::Dec(v)))
}

/// The background (HLIB-059): a paper size or a typed one, shown or not.
fn background(ui: &mut egui::Ui, i: &I18n, o: &Object, asks: &mut Vec<Ask>) {
    let id = o.id;
    let ((bw, bh), shown) = w2::background(o);
    ui.horizontal(|ui| {
        for (name, pw, ph) in w2::PRESETS {
            if ui.selectable_label((bw, bh) == (pw, ph), name).clicked() {
                asks.push(Box::new(move |s: &mut AppState| {
                    let set = |k: &'static str, v: f64| Change::set(id, k, Value::Dec(v));
                    let cs = vec![set(w2::WIDTH_KEY, pw), set(w2::HEIGHT_KEY, ph)];
                    s.library_commit("Background", cs)
                }));
            }
        }
    });
    egui::Grid::new("w2d_background").show(ui, |ui| {
        for (key, label, v) in [(w2::WIDTH_KEY, "Width", bw), (w2::HEIGHT_KEY, "Height", bh)] {
            if let Some(x) = number(ui, i, Node::Background, label, v).filter(|x| *x > 0.0) {
                asks.push(set_number(id, key, x));
            }
        }
    });
    let mut on = shown;
    if ui.checkbox(&mut on, i.tr("Show background")).changed() {
        asks.push(Box::new(move |s: &mut AppState| {
            s.set_window2d(id, w2::BACKGROUND_SHOWN_KEY, Value::Bool(on))
        }));
    }
}

/// The grid's distances (HLIB-059): both 0 hides it and frees the movement.
fn grid(ui: &mut egui::Ui, i: &I18n, o: &Object, asks: &mut Vec<Ask>) {
    let ((gx, gy), _) = w2::grid(o);
    egui::Grid::new("w2d_grid").show(ui, |ui| {
        for (key, label, v) in [
            (w2::GRID_X_KEY, "Distance X", gx),
            (w2::GRID_Y_KEY, "Distance Y", gy),
        ] {
            if let Some(x) = number(ui, i, Node::Grid, label, v).filter(|x| *x >= 0.0) {
                asks.push(set_number(o.id, key, x));
            }
        }
    });
}

/// The connecting point (HPRT-042): never made or removed, only moved and turned.
fn connecting_point(ui: &mut egui::Ui, i: &I18n, o: &Object, asks: &mut Vec<Ask>) {
    let (at, turned) = w2::connecting_point(o);
    egui::Grid::new("w2d_connecting").show(ui, |ui| {
        for (key, label, v) in [
            (w2::CP_X_KEY, "X", at.x),
            (w2::CP_Y_KEY, "Y", at.y),
            (w2::CP_ROTATION_KEY, "Rotation", turned),
        ] {
            if let Some(x) = number(ui, i, Node::ConnectingPoint, label, v) {
                asks.push(set_number(o.id, key, x));
            }
        }
    });
}

/// A point (HPRT-028, HPRT-041, HPRT-043): moved and turned; a dimension point also renamed
/// and given a customized length.
fn point(state: &AppState, ui: &mut egui::Ui, i: &I18n, o: &Object, asks: &mut Vec<Ask>) {
    let Ok(doc) = state.library_doc() else { return };
    let (id, key) = (o.id, Node::Object(o.id));
    let custom = o.text(p2::KIND_KEY) == p2::DIMENSION;
    egui::Grid::new("w2d_point").show(ui, |ui| {
        let l = ui.label(i.tr("Name")).id;
        let mut name = o.text(p2::NAME_KEY).to_string();
        if !custom {
            ui.label(&name)
                .on_hover_text(i.tr("Named as in the 3D window"));
        } else if kept(ui, "name", &mut name, |ui, t| {
            ui.add(text_field(t, 180.0)).labelled_by(l)
        }) {
            asks.push(Box::new(move |s: &mut AppState| {
                let c = p2::rename(s.library_doc()?, id, &name)?;
                s.library_commit("Rename point", vec![c])
            }));
        }
        ui.end_row();
        let (at, turned) = p2::placement(o);
        let mut to = [at.x, at.y, turned];
        let mut moved = false;
        for (label, v) in ["X", "Y", "Rotation"].into_iter().zip(&mut to) {
            if let Some(x) = number(ui, i, key, label, *v) {
                (*v, moved) = (x, true);
            }
        }
        if moved {
            asks.push(Box::new(move |s: &mut AppState| {
                let cs = p2::move_to(s.library_doc()?, id, pt(to[0], to[1]), to[2])?;
                s.library_commit("Move point", cs)
            }));
        }
        if o.text(p2::KIND_KEY) == p2::PIN {
            pin(ui, i, o, asks);
        }
        if custom {
            ui.label(i.tr("Length"));
            ui.label(format!("{:.2} mm", p2::length(doc, o)));
            ui.end_row();
            let l = p2::placed_length(doc, o);
            if let Some(l) = number(ui, i, key, "Customized length", l) {
                asks.push(Box::new(move |s: &mut AppState| {
                    use seized_core::units::{Quantity, UnitGroup};
                    let v = Value::Quantity(Quantity::in_base(UnitGroup::Length, l));
                    s.library_commit(
                        "Customized length",
                        vec![Change::set(id, p2::CUSTOM_LENGTH_KEY, v)],
                    )
                }));
            }
        }
    });
}

/// A round or square 2D pin, chosen from a list; whether it was changed.
fn pin_shape(ui: &mut egui::Ui, i: &I18n, label: &str, shape: &mut String) -> bool {
    let l = ui.label(i.tr(label)).id;
    let label_of = |k: &str| {
        p2::SHAPES
            .iter()
            .find(|(s, _)| *s == k)
            .unwrap_or(&p2::SHAPES[0])
    };
    let before = label_of(shape).0;
    let mut now = before;
    egui::ComboBox::from_id_salt("w2d_pin_shape")
        .selected_text(i.tr(label_of(shape).1))
        .show_ui(ui, |ui| {
            for (k, name) in p2::SHAPES {
                ui.selectable_value(&mut now, k, i.tr(name));
            }
        })
        .response
        .labelled_by(l);
    ui.end_row();
    *shape = now.to_string();
    now != before
}

/// What only a 2D pin has (HPRT-041): its shape, size and colour, and whether it is drawn
/// with its symbol.
fn pin(ui: &mut egui::Ui, i: &I18n, o: &Object, asks: &mut Vec<Ask>) {
    let id = o.id;
    let mut set = |key: &'static str, v: Value| {
        asks.push(Box::new(move |s: &mut AppState| {
            s.library_commit("2D pin", vec![Change::set(id, key, v)])
        }));
    };
    let mut shape = o.text(p2::SHAPE_KEY).to_string();
    if pin_shape(ui, i, "Shape", &mut shape) {
        set(p2::SHAPE_KEY, Value::Text(shape));
    }
    let size = o.get(p2::SIZE_KEY).and_then(Value::as_dec).unwrap_or(0.0);
    if let Some(x) = number(ui, i, Node::Object(id), "Size", size).filter(|x| *x > 0.0) {
        set(p2::SIZE_KEY, Value::Dec(x));
    }
    ui.label(i.tr("Color"));
    let mut color = o.text(p2::COLOR_KEY).to_string();
    if crate::harness_window3d_ui::color_field(ui, i, &mut color) {
        set(p2::COLOR_KEY, Value::Text(color));
    }
    ui.end_row();
    let l = ui.label(i.tr("Visible")).id;
    let mut on = o.get(p2::VISIBLE_KEY).and_then(Value::as_bool) != Some(false);
    if ui.checkbox(&mut on, "").labelled_by(l).changed() {
        set(p2::VISIBLE_KEY, Value::Bool(on));
    }
    ui.end_row();
}

/// How the library makes 2D pins (HPRT-041): the shape single ones get, the size and colour
/// of those for grouped pins and special components. Pins there already stay as they are.
fn pin_settings(state: &AppState, ui: &mut egui::Ui, i: &I18n, asks: &mut Vec<Ask>) {
    let root = state.library_doc().ok().and_then(|d| {
        d.of_class(seized_core::parts::DATABASE_CLASS)
            .find(|o| o.parent.is_none())
    });
    let Some(o) = root else { return };
    let id = o.id;
    let mut set = |key: &'static str, v: Value| {
        asks.push(Box::new(move |s: &mut AppState| {
            s.library_commit("New 2D pins", vec![Change::set(id, key, v)])
        }));
    };
    egui::CollapsingHeader::new(i.tr("New 2D pins"))
        .id_salt("w2d_pin_settings")
        .show(ui, |ui| {
            egui::Grid::new("w2d_pin_settings_grid").show(ui, |ui| {
                let mut shape = o.text(p2::PIN_SHAPE_SETTING).to_string();
                if pin_shape(ui, i, "Shape of single pins", &mut shape) {
                    set(p2::PIN_SHAPE_SETTING, Value::Text(shape));
                }
                // 0: as large as the pin in the 3D window.
                let size = o.get(p2::PIN_SIZE_SETTING).and_then(Value::as_dec);
                let label = "Size of grouped pins";
                let x = number(ui, i, Node::Environment, label, size.unwrap_or(0.0));
                if let Some(x) = x.filter(|x| *x >= 0.0) {
                    set(p2::PIN_SIZE_SETTING, Value::Dec(x));
                }
                ui.label(i.tr("Color of grouped pins"));
                let mut color = o.text(p2::PIN_COLOR_SETTING).to_string();
                if crate::harness_window3d_ui::color_field(ui, i, &mut color) {
                    set(p2::PIN_COLOR_SETTING, Value::Text(color));
                }
                ui.end_row();
            });
        });
}

/// An element's or a group's properties (HLIB-064); nothing of a merged group is edited but
/// where it stands (HPRT-047).
fn object(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    w: &mut Window2d,
    o: &Object,
    asks: &mut Vec<Ask>,
) {
    let id = o.id;
    let editable = state
        .library_doc()
        .and_then(|d| w2::check_editable(d, &[id]));
    if let Err(e) = &editable {
        ui.weak(i.tr(e));
    }
    if editable.is_ok() {
        egui::Grid::new("w2d_general").show(ui, |ui| {
            let l = ui.label(i.tr("Name")).id;
            let mut name = o.text(w2::ELEMENT_NAME_KEY).to_string();
            if kept(ui, "name", &mut name, |ui, t| {
                ui.add(text_field(t, 180.0)).labelled_by(l)
            }) {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.set_window2d(id, w2::ELEMENT_NAME_KEY, Value::Text(name))
                }));
            }
            ui.end_row();
            for (key, label) in [
                (w2::SELECTABLE_KEY, "Selectable"),
                (w2::HIGHLIGHTABLE_KEY, "Highlightable"),
            ] {
                let mut on = o.get(key).and_then(Value::as_bool) != Some(false);
                let l = ui.label(i.tr(label)).id;
                if ui.checkbox(&mut on, "").labelled_by(l).changed() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.set_window2d(id, key, Value::Bool(on))
                    }));
                }
                ui.end_row();
            }
        });
    }
    placement(state, ui, i, o, asks);
    if editable.is_err() {
        return;
    }
    let table = state.library_doc().ok().and_then(|d| ht::of(d, id));
    if let Some(t) = table
        && ui.button(i.tr("Table settings…")).clicked()
    {
        w.table = Some(crate::harness_window2d_table_ui::TableDialog::of(id, t));
    }
    if seized_core::groups::is_group(o) {
        return;
    }
    display(state, ui, i, w, o);
    if let Some(s) = graphics::shape_of(o) {
        geometry(ui, i, id, s, asks);
    }
    if o.class == seized_core::props::class::TEXT
        && w.formula.is_none()
        && ui.small_button(i.tr("Formula…")).clicked()
    {
        w.formula = Some(FormulaEdit {
            target: id,
            property: None,
            want: seized_core::formula::Type::Text,
            formula: seized_core::formula::Formula::of(o).unwrap_or_default(),
        });
    }
    if state.library_doc().is_ok_and(|d| wire_symbol(d, w.part)) {
        driven_properties(ui, i, o, &mut w.formula, asks);
    }
}

/// Position, rotation and scale (HLIB-064): of the lower left corner, or a text's insertion
/// point, from the background's.
fn placement(state: &AppState, ui: &mut egui::Ui, i: &I18n, o: &Object, asks: &mut Vec<Ask>) {
    let Ok(doc) = state.library_doc() else { return };
    let id = o.id;
    let area = w2::resolve(doc, &[id])
        .iter()
        .filter_map(|id| graphics::shape_of(doc.get(*id)?))
        .map(Shape::bounds)
        .reduce(seized_geom::Rect::union);
    let Some(at) = area.map(|r| r.min) else {
        return;
    };
    egui::Grid::new("w2d_placement").show(ui, |ui| {
        let key = Node::Object(id);
        for (label, v, along) in [("X", at.x, pt(1.0, 0.0)), ("Y", at.y, pt(0.0, 1.0))] {
            if let Some(x) = number(ui, i, key, label, v) {
                let d: Point = along * (x - v);
                asks.push(Box::new(move |s: &mut AppState| {
                    let cs = w2::transform(s.library_doc()?, &[id], &Transform::translate(d));
                    s.library_commit("Move", cs)
                }));
            }
        }
        let (r, scale) = w2::rotation_and_scale(o);
        let turned = number(ui, i, key, "Rotation", r);
        let scaled = number(ui, i, key, "Scale", scale);
        if turned.is_some() || scaled.is_some() {
            let (r, scale) = (turned.unwrap_or(r), scaled.unwrap_or(scale));
            asks.push(Box::new(move |s: &mut AppState| {
                let cs = w2::set_rotation_and_scale(s.library_doc()?, id, r, scale)?;
                s.library_commit("Rotate and scale", cs)
            }));
        }
    });
}

/// How the selected objects of the first one's kind are drawn (HLIB-064): colour, line type
/// and thickness, fill, font and alignment, a dimension's own properties.
fn display(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, w: &mut Window2d, o: &Object) {
    let same: Vec<ObjectId> = {
        let Ok(doc) = state.library_doc() else { return };
        w.objects()
            .into_iter()
            .filter(|id| doc.get(*id).is_some_and(|x| x.class == o.class))
            .filter(|id| w2::check_editable(doc, &[*id]).is_ok())
            .collect()
    };
    const LEFT_OUT: [&str; 5] = [
        // A library has no layers to choose, and its texts no path functions or documents.
        seized_core::layers::LAYER_KEY,
        seized_core::path_text::KEY,
        seized_core::text::SPECIAL_KEY,
        seized_core::text::HYPERLINK_KEY,
        seized_core::text::HYPERLINK_DESCRIPTION_KEY,
    ];
    let own = [
        w2::ELEMENT_NAME_KEY,
        w2::SELECTABLE_KEY,
        w2::HIGHLIGHTABLE_KEY,
    ];
    let rows: Vec<_> = pp::rows_for(state, GridDoc::Library, &o.class, &same, pp::Mode::All)
        .into_iter()
        .filter(|(d, _)| !d.read_only && !d.internal)
        .filter(|(d, _)| {
            d.key == seized_core::text::CONTENT_KEY
                || ["Format", "Dimensioning"].contains(&d.category.as_str())
        })
        .filter(|(d, _)| !LEFT_OUT.contains(&d.key.as_str()) && !own.contains(&d.key.as_str()))
        .collect();
    egui::CollapsingHeader::new(i.tr("Display"))
        .default_open(true)
        .show(ui, |ui| {
            let edit = pp::property_grid(
                state,
                GridDoc::Library,
                ui,
                "w2d_display",
                &o.class,
                &same,
                &rows,
                "",
            );
            if let Some(e) = edit {
                let fmt = state.display_format();
                pp::apply_edit(state, GridDoc::Library, e, &fmt);
                w.message = state.prop_ui.message.take();
            }
        });
}

/// The element's points and lengths (HLIB-064: what is specific to it).
fn geometry(ui: &mut egui::Ui, i: &I18n, id: ObjectId, s: &Shape, asks: &mut Vec<Ask>) {
    egui::CollapsingHeader::new(i.tr("Geometry"))
        .default_open(true)
        .show(ui, |ui| {
            egui::Grid::new("w2d_geometry").show(ui, |ui| {
                for (n, f) in s.fields().into_iter().enumerate() {
                    let name = match f.point {
                        Some(p) => format!("{} {p}", i.tr(f.name)),
                        None => i.tr(f.name).to_string(),
                    };
                    if !f.editable {
                        ui.label(name);
                        ui.weak(format!("{:.2}", f.value));
                        ui.end_row();
                        continue;
                    }
                    if let Some(v) = number(ui, i, Node::Object(id), &name, f.value) {
                        let s = s.clone();
                        asks.push(Box::new(move |a: &mut AppState| {
                            let s = s
                                .with_field(n, v)
                                .ok_or("that value does not make the element")?;
                            a.set_window2d(id, graphics::GEOMETRY_KEY, Value::Shape(s))
                        }));
                    }
                }
            });
        });
}

/// The formula editor, while open: on a text (HDOC-017) or a wire symbol element's property
/// (HPRT-039).
fn formula(state: &AppState, ui: &mut egui::Ui, i: &I18n, w: &mut Window2d, asks: &mut Vec<Ask>) {
    let Ok(doc) = state.library_doc() else { return };
    let Some(edit) = &mut w.formula else { return };
    let (target, property) = (edit.target, edit.property);
    let opener = if wire_symbol(doc, w.part) {
        Opener::WireSymbol
    } else {
        Opener::Symbol
    };
    let done = crate::formula_ui::editor(ui, i, opener, &mut edit.formula, edit.want);
    if done == Some(true) {
        let f = edit.formula.clone();
        asks.push(Box::new(move |s: &mut AppState| match property {
            None => s.set_window2d(target, seized_core::formula::FORMULA_KEY, f.to_value()),
            Some(p) => {
                let doc = s.library_doc()?;
                let o = doc.get(target).ok_or("The element is gone")?;
                let c = seized_core::harness_symbol::set_formula(o, p, Some(f))?;
                s.library_commit("Formula", vec![c])
            }
        }));
    }
    if done.is_some() {
        w.formula = None;
    }
}

/// A wire symbol element's formula-driven properties (HPRT-039): assigned ones in blue,
/// unassigned in grey; Edit opens the formula editor ending in the property's type, Clear
/// removes the formula.
fn driven_properties(
    ui: &mut egui::Ui,
    i: &I18n,
    o: &Object,
    editing: &mut Option<FormulaEdit>,
    asks: &mut Vec<Ask>,
) {
    use seized_core::harness_symbol as hs;
    let set = hs::formulas(o);
    egui::Grid::new("w2d_driven").show(ui, |ui| {
        for (key, name, ty) in hs::driven(o) {
            let assigned = set.get(key);
            let color = if assigned.is_some() {
                egui::Color32::from_rgb(60, 120, 220)
            } else {
                egui::Color32::GRAY
            };
            ui.colored_label(color, i.tr(name));
            ui.label(assigned.map(|f| f.describe()).unwrap_or_default());
            if editing.is_none() && ui.small_button(i.tr("Edit")).clicked() {
                *editing = Some(FormulaEdit {
                    target: o.id,
                    property: Some(key),
                    want: ty,
                    formula: assigned.cloned().unwrap_or_default(),
                });
            }
            if assigned.is_some() && ui.small_button(i.tr("Clear")).clicked() {
                let id = o.id;
                asks.push(Box::new(move |s: &mut AppState| {
                    let doc = s.library_doc()?;
                    let c = hs::set_formula(doc.get(id).ok_or("The element is gone")?, key, None)?;
                    s.library_commit("Clear formula", vec![c])
                }));
            }
            ui.end_row();
        }
    });
}
