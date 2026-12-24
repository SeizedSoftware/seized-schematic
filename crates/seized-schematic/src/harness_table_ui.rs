//! Tables, balloons and the raster of nailboards and cable drawings in the desktop (T10.67,
//! T10.68, T14.24; spec HDOC-015, HDOC-019, HDOC-023 to HDOC-028, HDOC-033, HDOC-034): the
//! Nailboard window's section placing them, and the window with the settings of the tables
//! being edited. A display configuration's page of table defaults shows the same settings.

use eframe::egui;
use seized_core::color::Background;
use seized_core::format::{Choice, LineType};
use seized_core::harness_board_balloons as balloons;
use seized_core::harness_board_bound as bb;
use seized_core::harness_board_raster::{self as br, Raster};
use seized_core::harness_board_tables::{self as bt, Kind, Notes, Settings, Shown, Sort, Spec};
use seized_core::harness_doc as hd;
use seized_core::harness_library::ItemType;
use seized_core::harness_nailboard as nb;
use seized_core::harness_reports::Column as ReportColumn;
use seized_core::harness_spot::Spot;
use seized_core::harness_table as ht;
use seized_core::object::{Document, Object, ObjectId};
use seized_core::table_filter;

use crate::harness_board_tools::BoardTool;
use crate::harness_library_ui::Ask;
use crate::i18n::I18n;
use crate::state::AppState;
use crate::table_filter_ui::Column;

/// The pages of a table's settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Table,
    Columns,
    Filter,
    Types,
    Look,
    Content,
}

/// The window on tables being edited.
#[derive(Debug, Clone)]
pub struct TableWindow {
    board: ObjectId,
    /// The tables, all of one kind; the first one's settings are shown.
    tables: Vec<ObjectId>,
    page: Page,
}

/// What the editor needs to know of the table it is for.
struct Of<'a> {
    kind: Kind,
    /// The visible columns with their type, for the filter.
    columns: &'a [Column],
    /// It edits a display configuration's settings for all tables of the kind.
    defaults: bool,
    /// The drawing the table is on, whose translation names the columns (HDOC-049).
    drawing: Option<&'a Object>,
}

/// A colour: its swatch and the palette.
fn color(ui: &mut egui::Ui, i: &I18n, bg: Background, c: &mut i64, name: &str) -> bool {
    crate::harness_display_ui::color(ui, i, bg, c, name)
}

fn check(ui: &mut egui::Ui, i: &I18n, on: &mut bool, label: &str) -> bool {
    ui.checkbox(on, i.tr(label)).changed()
}

fn line_text(ui: &mut egui::Ui, i: &I18n, label: &str, text: &mut String) -> bool {
    ui.horizontal(|ui| {
        let l = ui.label(i.tr(label));
        crate::widgets::kept_line(ui, ("harness_table_text", label), &l, text)
    })
    .inner
}

/// The page `page` of settings `s`; whether they changed. A display configuration shows it
/// with `defaults`.
fn editor(
    ui: &mut egui::Ui,
    i: &I18n,
    bg: Background,
    of: &Of,
    page: Page,
    s: &mut Settings,
    error: &mut Option<String>,
) -> bool {
    let kind = of.kind;
    match page {
        Page::Table => {
            let mut c = false;
            if of.defaults && matches!(kind, Kind::Connector | Kind::Special) {
                c |= check(ui, i, &mut s.place, "Place a table beside each");
            }
            c |= check(ui, i, &mut s.use_title, "Use title");
            if s.use_title {
                c |= line_text(ui, i, "Title", &mut s.title);
            }
            c |= check(ui, i, &mut s.use_header, "Use header");
            if s.use_header {
                c |= check(ui, i, &mut s.look.header_at_bottom, "Header at bottom");
            }
            c |= check(ui, i, &mut s.use_note, "Use note");
            if s.use_note {
                c |= line_text(ui, i, "Note", &mut s.note);
            }
            c |= check(ui, i, &mut s.look.auto_size, "Texts fill their cells");
            c |= check(ui, i, &mut s.look.auto_fit, "Cells fit their texts");
            c |= lines_shown(ui, i, &mut s.look);
            if matches!(kind, Kind::Connector | Kind::Special) {
                c |= check(ui, i, &mut s.pins_without_wires, "Show pins without wires");
                c |= check(ui, i, &mut s.wires_without_pins, "Show wires without pins");
            }
            for (key, label) in kind.options() {
                let mut on = s.options.iter().any(|o| o == key);
                if check(ui, i, &mut on, label) {
                    s.options.retain(|o| o != key);
                    if on {
                        s.options.push((*key).to_string());
                    }
                    c = true;
                }
            }
            c
        }
        Page::Columns => columns(ui, i, of, s),
        Page::Filter => crate::table_filter_ui::builder(
            ui,
            i,
            egui::Id::unique(("harness_table_filter", kind)),
            of.columns,
            &mut s.filter,
            error,
        ),
        Page::Types => types(ui, i, &mut s.types_first),
        Page::Look => look(ui, i, bg, &mut s.look),
        Page::Content => false,
    }
}

fn columns(ui: &mut egui::Ui, i: &I18n, of: &Of, s: &mut Settings) -> bool {
    use seized_core::harness_translation as trn;
    let kind = of.kind;
    let texts = of.drawing.and_then(trn::kept);
    let name = |caption: &str| match of.drawing {
        Some(d) => trn::shown(d, texts.as_ref(), caption),
        None => caption.to_string(),
    };
    let mut shown = s.shown(kind);
    let changed = columns_editor(
        ui,
        i,
        kind.key(),
        kind.columns(),
        &|k| kind.column(k),
        &name,
        &mut shown,
    );
    if changed {
        s.columns = shown;
        // The widths were for the columns before.
        s.look.widths.clear();
    }
    changed
}

/// The columns of a table or a report (HDOC-023, HDOC-056): the shown ones first, in their
/// order, a click on Sort going through ascending, descending and none; the others of
/// `available` below, and a field adding one for a user-defined property. The last shown one
/// stays. `name` is what the document calls a caption. Whether `shown` changed.
pub fn columns_editor(
    ui: &mut egui::Ui,
    i: &I18n,
    salt: &str,
    available: &[ReportColumn],
    column: &dyn Fn(&str) -> Option<ReportColumn>,
    name: &dyn Fn(&str) -> String,
    shown: &mut Vec<Shown>,
) -> bool {
    let before = shown.clone();
    let id = egui::Id::unique(("harness_table_columns", salt));
    let (mut find, mut own): (String, String) = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut find).labelled_by(l.id);
    });
    let fits = |c: &str| {
        find.trim().is_empty()
            || i.tr(&name(c))
                .to_lowercase()
                .contains(&find.trim().to_lowercase())
    };
    egui::Grid::new(("harness_table_shown", salt))
        .striped(true)
        .show(ui, |ui| {
            for (k, c) in before.iter().enumerate() {
                let Some(col) = column(&c.key).filter(|x| fits(&x.caption)) else {
                    continue;
                };
                let mut on = true;
                if ui
                    .add_enabled(
                        before.len() > 1,
                        egui::Checkbox::new(&mut on, i.tr(&name(&col.caption))),
                    )
                    .changed()
                {
                    shown.remove(k);
                }
                let arrow = match c.sort {
                    Some(Sort::Ascending) => "Ascending",
                    Some(Sort::Descending) => "Descending",
                    None => "Sort",
                };
                if ui.small_button(i.tr(arrow)).clicked() {
                    shown[k].sort = match c.sort {
                        None => Some(Sort::Ascending),
                        Some(Sort::Ascending) => Some(Sort::Descending),
                        Some(Sort::Descending) => None,
                    };
                }
                for (label, to) in [("Up", k.wrapping_sub(1)), ("Down", k + 1)] {
                    let b = egui::Button::new(i.tr(label)).small();
                    if ui.add_enabled(to < before.len(), b).clicked() {
                        shown.swap(k, to);
                    }
                }
                ui.end_row();
            }
        });
    ui.separator();
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("User-defined property"));
        ui.text_edit_singleline(&mut own).labelled_by(l.id);
        use seized_core::harness_report_keywords as kw;
        let key = format!("{}{}", kw::USERDEF_PREFIX, kw::escape(own.trim()));
        let new = !own.trim().is_empty() && !before.iter().any(|c| c.key == key);
        if ui
            .add_enabled(new, egui::Button::new(i.tr("Add column")))
            .clicked()
        {
            shown.push(Shown::new(&key));
            own.clear();
        }
    });
    for c in available {
        if before.iter().any(|x| x.key == c.key) || !fits(&c.caption) {
            continue;
        }
        let mut on = false;
        if ui.checkbox(&mut on, i.tr(&name(&c.caption))).changed() {
            shown.push(Shown::new(&c.key));
        }
    }
    ui.data_mut(|d| d.insert_temp(id, (find, own)));
    *shown != before
}

/// The part types listed first, in their order (HDOC-015).
fn types(ui: &mut egui::Ui, i: &I18n, first: &mut Vec<String>) -> bool {
    let before = first.clone();
    ui.weak(i.tr("Parts of these types stand first, before any column sorts"));
    egui::Grid::new("harness_table_types").show(ui, |ui| {
        for (k, key) in before.iter().enumerate() {
            let mut on = true;
            let label = ItemType::of(key).map_or("", ItemType::label);
            if ui.checkbox(&mut on, i.tr(label)).changed() {
                first.retain(|x| x != key);
            }
            for (label, to) in [("Up", k.wrapping_sub(1)), ("Down", k + 1)] {
                let b = egui::Button::new(i.tr(label)).small();
                if ui.add_enabled(to < before.len(), b).clicked() {
                    first.swap(k, to);
                }
            }
            ui.end_row();
        }
    });
    ui.separator();
    for t in ItemType::ALL {
        let mut on = false;
        if !before.iter().any(|k| k == t.key()) && ui.checkbox(&mut on, i.tr(t.label())).changed() {
            first.push(t.key().to_string());
        }
    }
    *first != before
}

fn length(ui: &mut egui::Ui, v: &mut f64, range: std::ops::RangeInclusive<f64>, l: egui::Id) {
    ui.add(
        egui::DragValue::new(v)
            .range(range)
            .speed(0.1)
            .suffix(" mm"),
    )
    .labelled_by(l);
}

/// A text's font, size and colour.
pub(crate) fn text_style(
    ui: &mut egui::Ui,
    i: &I18n,
    bg: Background,
    label: &str,
    t: &mut ht::TextStyle,
) -> bool {
    let name = i.tr(label).to_string();
    let l = ui.label(&name);
    let before = *t;
    let font = |f: i64| {
        let k = usize::try_from(f.max(1) - 1).unwrap_or(0);
        seized_core::text::FONT_LABELS.get(k).copied().unwrap_or("")
    };
    egui::ComboBox::from_id_salt(("harness_table_font", label))
        .selected_text(i.tr(font(t.font)))
        .show_ui(ui, |ui| {
            for f in 1..=seized_core::text::FONT_SLOTS {
                ui.selectable_value(&mut t.font, f, i.tr(font(f)));
            }
        })
        .response
        .labelled_by(l.id);
    length(ui, &mut t.size, 0.5..=100.0, l.id);
    color(ui, i, bg, &mut t.color, &name);
    ui.checkbox(&mut t.bold, i.tr("Bold"));
    ui.checkbox(&mut t.italic, i.tr("Italic"));
    ui.end_row();
    *t != before
}

/// Whether the border and the lines between the cells show.
pub fn lines_shown(ui: &mut egui::Ui, i: &I18n, l: &mut ht::Look) -> bool {
    let mut c = false;
    for (off, label) in [
        (&mut l.no_border, "Show border"),
        (&mut l.no_grid, "Show grid lines"),
    ] {
        let mut on = !*off;
        c |= check(ui, i, &mut on, label);
        *off = !on;
    }
    c
}

/// A line's type, thickness and colour.
pub(crate) fn line_style(
    ui: &mut egui::Ui,
    i: &I18n,
    bg: Background,
    label: &str,
    s: &mut ht::LineStyle,
) -> bool {
    let name = i.tr(label).to_string();
    let l = ui.label(&name);
    let before = *s;
    let kind = |c: i64| {
        LineType::ALL
            .iter()
            .find(|t| t.code() == c)
            .map_or("", |t| t.name())
    };
    egui::ComboBox::from_id_salt(("harness_table_line", label))
        .selected_text(i.tr(kind(s.line_type)))
        .show_ui(ui, |ui| {
            for t in LineType::ALL {
                ui.selectable_value(&mut s.line_type, t.code(), i.tr(t.name()));
            }
        })
        .response
        .labelled_by(l.id);
    length(ui, &mut s.thickness, 0.0..=10.0, l.id);
    color(ui, i, bg, &mut s.color, &name);
    ui.end_row();
    *s != before
}

/// The fonts, lines and backgrounds of a table.
pub fn look(ui: &mut egui::Ui, i: &I18n, bg: Background, l: &mut ht::Look) -> bool {
    let mut c = false;
    egui::Grid::new("harness_table_look").show(ui, |ui| {
        for (label, t) in [
            ("Content", &mut l.content),
            ("Header", &mut l.header),
            ("Title", &mut l.title),
            ("Note", &mut l.note),
        ] {
            c |= text_style(ui, i, bg, label, t);
        }
        for (label, s) in [("Grid lines", &mut l.grid), ("Border lines", &mut l.border)] {
            c |= line_style(ui, i, bg, label, s);
        }
        for (label, b) in [
            ("Header background", &mut l.header_back),
            ("Odd rows background", &mut l.odd_back),
            ("Even rows background", &mut l.even_back),
        ] {
            let name = i.tr(label).to_string();
            ui.label(&name);
            c |= color(ui, i, bg, &mut b.color, &name);
            let l = ui.label(i.tr("Opacity"));
            let r = ui.add(
                egui::DragValue::new(&mut b.opacity)
                    .range(0.0..=100.0)
                    .suffix(" %"),
            );
            c |= r.labelled_by(l.id).changed();
            ui.end_row();
        }
    });
    c
}

fn pages(ui: &mut egui::Ui, i: &I18n, content: bool, page: &mut Page) {
    ui.horizontal(|ui| {
        for (p, label) in [
            (Page::Table, "Table"),
            (Page::Columns, "Columns"),
            (Page::Filter, "Filter"),
            (Page::Types, "Order by type"),
            (Page::Look, "Look"),
            (Page::Content, "Content"),
        ] {
            if p != Page::Content || content {
                ui.selectable_value(page, p, i.tr(label));
            }
        }
    });
    if *page == Page::Content && !content {
        *page = Page::Table;
    }
    ui.separator();
}

/// A display configuration's table defaults (HDOC-015) for one kind of table; the changed
/// settings, when they were.
pub fn defaults(
    ui: &mut egui::Ui,
    i: &I18n,
    bg: Background,
    set: &seized_core::harness_display::DisplaySet,
    cable_drawing: bool,
    error: &mut Option<String>,
) -> Option<(Kind, Settings)> {
    let id = egui::Id::unique("harness_table_defaults");
    let (mut kind, mut page): (Kind, Page) = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    if !Kind::offered(cable_drawing).any(|k| k == kind) {
        kind = Kind::default();
    }
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Kind of table"));
        kind_combo(
            ui,
            i,
            "harness_table_defaults_kind",
            cable_drawing,
            &mut kind,
        )
        .labelled_by(l.id);
    });
    pages(ui, i, false, &mut page);
    ui.data_mut(|d| d.insert_temp(id, (kind, page)));
    let mut s = set.tables.get(kind.key()).cloned().unwrap_or_default();
    let visible: Vec<Column> = s
        .shown(kind)
        .iter()
        .filter_map(|c| Some((kind.column(&c.key)?.caption.to_string(), None)))
        .collect();
    let of = Of {
        kind,
        columns: &visible,
        defaults: true,
        drawing: None,
    };
    editor(ui, i, bg, &of, page, &mut s, error).then_some((kind, s))
}

fn kind_combo(
    ui: &mut egui::Ui,
    i: &I18n,
    salt: &str,
    cable_drawing: bool,
    kind: &mut Kind,
) -> egui::Response {
    egui::ComboBox::from_id_salt(salt)
        .selected_text(i.tr(kind.label()))
        .show_ui(ui, |ui| {
            for k in Kind::offered(cable_drawing) {
                ui.selectable_value(kind, k, i.tr(k.label()));
            }
        })
        .response
}

impl AppState {
    /// The window on the settings of `tables` of `board`, all of the first one's kind.
    pub fn edit_board_tables(
        &mut self,
        board: ObjectId,
        tables: Vec<ObjectId>,
    ) -> Result<(), String> {
        if tables.is_empty() {
            return Err("There is no table of this kind".into());
        }
        self.harness_tables = Some(TableWindow {
            board,
            tables,
            page: Page::default(),
        });
        Ok(())
    }

    /// The spec of table `g` changed by `change`, the table drawn again.
    fn change_board_table(
        &mut self,
        board: ObjectId,
        g: ObjectId,
        label: &str,
        change: impl FnOnce(&mut Spec),
    ) -> Result<(), String> {
        self.board_tables(board, label, |d, n| {
            let mut spec = d.get(g).and_then(Spec::of).ok_or("The table is gone")?;
            change(&mut spec);
            Ok(bt::redraw(d, n, g, &spec))
        })
    }
}

/// The window on the tables being edited.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut w) = state.harness_tables.take() else {
        return;
    };
    let i = state.i18n.clone();
    let bg = Background::from_key(&state.settings.text("user.graphics.background"));
    let Ok(doc) = state.project_doc() else { return };
    w.tables.retain(|g| doc.get(*g).is_some());
    let Some((g, spec, board)) = w.tables.first().and_then(|g| {
        let spec = Spec::of(doc.get(*g)?)?;
        Some((*g, spec, doc.get(w.board)?))
    }) else {
        return;
    };
    let mut open = true;
    let mut asks: Vec<Ask> = Vec::new();
    let mut error = None;
    egui::Window::new(format!(
        "{} – {}",
        i.tr("Table settings"),
        i.tr(spec.kind.label())
    ))
    .id(egui::Id::unique("harness_table_window"))
    .default_size([460.0, 420.0])
    .open(&mut open)
    .show(ctx, |ui| {
        top(ui, &i, &w, g, &spec, &mut asks);
        let content = matches!(spec.kind, Kind::Notes | Kind::Header);
        pages(ui, &i, content, &mut w.page);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if w.page == Page::Content {
                    match spec.kind {
                        Kind::Header => header(ui, &i, w.board, board, g, &spec, &mut asks),
                        _ => notes(ui, &i, w.board, g, &spec, &mut asks),
                    }
                    return;
                }
                let before = spec.settings(doc, board);
                let mut after = before.clone();
                // The types of the columns by all the rows, not only those that pass.
                let mut whole = spec.clone();
                whole.own = Some(Settings {
                    filter: None,
                    ..before.clone()
                });
                let visible: Vec<Column> = if w.page == Page::Filter {
                    table_filter::columns(&bt::cells(doc, board, &whole))
                        .into_iter()
                        .map(|(c, n)| (c, Some(n)))
                        .collect()
                } else {
                    Vec::new()
                };
                let of = Of {
                    kind: spec.kind,
                    columns: &visible,
                    defaults: false,
                    drawing: Some(board),
                };
                if editor(ui, &i, bg, &of, w.page, &mut after, &mut error) {
                    let (b, tables) = (w.board, w.tables.clone());
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.board_tables(b, "Table settings", |d, n| {
                            Ok(bt::edit(d, n, &tables, &|_, s| {
                                bt::take_changes(s, &before, &after)
                            }))
                        })
                    }));
                }
            });
    });
    if open {
        state.harness_tables = Some(w);
    }
    if let Some(e) = error {
        state.report_error(e);
    }
    for a in asks {
        if let Err(e) = a(state) {
            state.report_error(e);
        }
    }
}

/// What a table has besides its settings: its name, scale and corners, and whose settings it
/// has.
fn top(
    ui: &mut egui::Ui,
    i: &I18n,
    w: &TableWindow,
    g: ObjectId,
    spec: &Spec,
    asks: &mut Vec<Ask>,
) {
    let board = w.board;
    if w.tables.len() > 1 {
        ui.weak(format!(
            "{} {}",
            w.tables.len(),
            i.tr("tables edited together")
        ));
    } else {
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Name"));
            let mut t = spec.name.clone();
            if crate::widgets::kept_line(ui, (g, "name"), &l, &mut t) {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.change_board_table(board, g, "Table settings", |x| x.name = t)
                }));
            }
        });
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Scale factor"));
            let mut k = spec.scale.unwrap_or(1.0);
            let r = ui
                .add(egui::DragValue::new(&mut k).range(0.1..=20.0).speed(0.05))
                .labelled_by(l.id);
            if r.changed() {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.change_board_table(board, g, "Table settings", |x| {
                        x.scale = ((k - 1.0).abs() > 1e-9).then_some(k)
                    })
                }));
            }
        });
    }
    ui.horizontal(|ui| {
        if spec.own.is_none() {
            ui.weak(i.tr("As the display configuration says"));
        } else if ui
            .button(i.tr("Follow the display configuration"))
            .clicked()
        {
            let tables = w.tables.clone();
            asks.push(Box::new(move |s: &mut AppState| {
                s.board_tables(board, "Table settings", |d, n| {
                    Ok(tables
                        .iter()
                        .filter_map(|g| {
                            let mut spec = Spec::of(d.get(*g)?)?;
                            spec.own = None;
                            Some(bt::redraw(d, n, *g, &spec))
                        })
                        .flatten()
                        .collect())
                })
            }));
        }
        if ui.button(i.tr("Fit")).clicked() {
            let tables = w.tables.clone();
            asks.push(Box::new(move |s: &mut AppState| {
                s.board_tables(board, "Fit", |d, n| Ok(bt::fit(d, n, &tables)))
            }));
        }
    });
}

/// A drawing header's fields, locked to the General info or unlocked with an own value
/// (HDOC-033).
fn header(
    ui: &mut egui::Ui,
    i: &I18n,
    board: ObjectId,
    o: &Object,
    g: ObjectId,
    spec: &Spec,
    asks: &mut Vec<Ask>,
) {
    let mut put = |field: &'static str, v: Option<String>| {
        asks.push(Box::new(move |s: &mut AppState| {
            s.board_tables(board, "Lock value", |d, n| {
                bt::set_header_field(d, n, g, field, v.as_deref())
            })
        }));
    };
    egui::Grid::new("harness_table_header").show(ui, |ui| {
        for (field, value) in bt::header_fields(o) {
            let own = spec.header.iter().find(|(f, _)| f == field).map(|(_, v)| v);
            let l = ui.label(i.tr(field));
            let mut locked = own.is_none();
            if ui.checkbox(&mut locked, i.tr("Lock value")).changed() {
                put(field, (!locked).then(|| value.clone()));
            }
            match own.cloned() {
                Some(mut t) => {
                    if crate::widgets::kept_line(ui, (g, field), &l, &mut t) {
                        put(field, Some(t));
                    }
                }
                None => {
                    ui.weak(value);
                }
            }
            ui.end_row();
        }
    });
}

/// A notes table's file and its notes: their order and which are shown (HDOC-027).
fn notes(
    ui: &mut egui::Ui,
    i: &I18n,
    board: ObjectId,
    g: ObjectId,
    spec: &Spec,
    asks: &mut Vec<Ask>,
) {
    let Some(n) = &spec.notes else { return };
    ui.horizontal(|ui| {
        ui.label(&n.file);
        if ui.button(i.tr("Read again")).clicked() {
            let file = n.file.clone();
            asks.push(Box::new(move |s: &mut AppState| {
                let text = std::fs::read_to_string(&file).map_err(|e| format!("{file}: {e}"))?;
                s.change_board_table(board, g, "Drawing notes", |x| {
                    if let Some(n) = &mut x.notes {
                        n.text = text;
                    }
                })
            }));
        }
    });
    if let Some(order) = notes_list(ui, i, n) {
        asks.push(Box::new(move |s: &mut AppState| {
            s.change_board_table(board, g, "Drawing notes", |x| {
                if let Some(n) = &mut x.notes {
                    n.order = order;
                }
            })
        }));
    }
}

/// The notes with a tick and their place; the new order when it was changed.
fn notes_list(ui: &mut egui::Ui, i: &I18n, n: &Notes) -> Option<Vec<(String, bool)>> {
    let list = n.list();
    let before: Vec<(String, bool)> = list.iter().map(|(n, _, on)| (n.clone(), *on)).collect();
    let mut order = before.clone();
    egui::Grid::new("harness_table_notes")
        .striped(true)
        .show(ui, |ui| {
            for (k, (name, text, _)) in list.iter().enumerate() {
                ui.checkbox(&mut order[k].1, name);
                ui.label(text);
                for (label, to) in [("Up", k.wrapping_sub(1)), ("Down", k + 1)] {
                    let b = egui::Button::new(i.tr(label)).small();
                    if ui.add_enabled(to < list.len(), b).clicked() {
                        order.swap(k, to);
                    }
                }
                ui.end_row();
            }
        });
    (order != before).then_some(order)
}

/// What is being typed for the next table.
#[derive(Debug, Clone)]
struct Draft {
    kind: Kind,
    subject: Option<ObjectId>,
    file: String,
    separator: String,
    /// The file as read, its notes ordered and ticked before placing.
    notes: Option<Notes>,
}

impl Draft {
    /// The notes file and its separator as the settings have them (HDOC-066).
    fn new(s: &seized_core::settings::Settings) -> Draft {
        use seized_core::harness_prefs as prefs;
        Draft {
            kind: Kind::default(),
            subject: None,
            file: s.text(prefs::NOTES_FILE_SETTING),
            separator: s.text(prefs::NOTES_SEPARATOR_SETTING),
            notes: None,
        }
    }
}

fn separator(t: &str) -> char {
    t.chars().next().unwrap_or(';')
}

/// The Nailboard window's section.
pub fn section(
    ui: &mut egui::Ui,
    (doc, settings): (&Document, &seized_core::settings::Settings),
    o: &Object,
    i: &I18n,
    bg: Background,
    asks: &mut Vec<Ask>,
) {
    let board = o.id;
    let Some(page) = ObjectId::parse(o.text(nb::PAGE_KEY)) else {
        return;
    };
    egui::CollapsingHeader::new(i.tr("Tables and balloons"))
        .id_salt("harness_board_tables")
        .show(ui, |ui| {
            place(ui, (doc, settings), o, i, page, asks);
            placed(ui, doc, i, board, page, asks);
            ui.horizontal(|ui| {
                if ui.button(i.tr("Balloons for all")).clicked() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.board_tables(board, "Balloons", |d, n| balloons::place(d, n, None))
                    }));
                }
                if ui.button(i.tr("Balloons for selected")).clicked() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        let only = s.selected_board_placements();
                        if only.is_empty() {
                            return Err("Select the parts' symbols on the board".into());
                        }
                        s.board_tables(board, "Balloons", |d, n| balloons::place(d, n, Some(&only)))
                    }));
                }
            });
        });
    egui::CollapsingHeader::new(i.tr("Raster"))
        .id_salt("harness_board_raster")
        .show(ui, |ui| raster(ui, doc, i, bg, board, asks));
}

/// Placing a table: its kind, what it is about, and where.
fn place(
    ui: &mut egui::Ui,
    (doc, settings): (&Document, &seized_core::settings::Settings),
    o: &Object,
    i: &I18n,
    page: ObjectId,
    asks: &mut Vec<Ask>,
) {
    let board = o.id;
    let id = egui::Id::unique(("harness_board_table", board));
    let mut d: Draft = ui
        .data(|x| x.get_temp(id))
        .unwrap_or_else(|| Draft::new(settings));
    ui.horizontal(|ui| {
        kind_combo(
            ui,
            i,
            "board_table_kind",
            nb::is_cable_drawing(o),
            &mut d.kind,
        );
    });
    if d.kind.subject().is_some() {
        let choices: Vec<ObjectId> = if d.kind == Kind::Content {
            bb::choices_on_page(doc, page)
                .into_iter()
                .filter_map(|s| match s {
                    Spot::At(id) => Some(id),
                    _ => None,
                })
                .collect()
        } else {
            nb::objects(doc, o)
                .into_iter()
                .filter(|p| p.class == hd::PLACEMENT_CLASS && d.kind.takes(doc, p))
                .map(|p| p.id)
                .collect()
        };
        let name = |c: ObjectId| {
            if d.kind == Kind::Content {
                bb::point_label(doc, c.into())
            } else {
                doc.get(c)
                    .map(|p| p.text(hd::NAME_KEY).to_string())
                    .unwrap_or_default()
            }
        };
        let mut subject = d
            .subject
            .filter(|x| choices.contains(x))
            .or(choices.first().copied());
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Object"));
            egui::ComboBox::from_id_salt(("board_table_subject", board))
                .selected_text(subject.map(name).unwrap_or_default())
                .show_ui(ui, |ui| {
                    for c in &choices {
                        ui.selectable_value(&mut subject, Some(*c), name(*c));
                    }
                })
                .response
                .labelled_by(l.id);
        });
        d.subject = subject;
    }
    if d.kind == Kind::Notes {
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Notes file"));
            ui.text_edit_singleline(&mut d.file).labelled_by(l.id);
            let l = ui.label(i.tr("Separator"));
            ui.add(egui::TextEdit::singleline(&mut d.separator).desired_width(20.0))
                .labelled_by(l.id);
            if ui.button(i.tr("Read again")).clicked() {
                d.notes = None;
            }
        });
        let (file, sep) = (d.file.trim().to_string(), separator(&d.separator));
        if d.notes
            .as_ref()
            .is_none_or(|n| n.file != file || n.separator != sep)
        {
            d.notes = std::fs::read_to_string(&file).ok().map(|text| Notes {
                file,
                text,
                separator: sep,
                order: Vec::new(),
            });
        }
        if let Some(n) = &mut d.notes
            && let Some(order) = notes_list(ui, i, n)
        {
            n.order = order;
        }
    }
    if ui.button(i.tr("Place table")).clicked() {
        let spec = Spec {
            subject: d.subject.filter(|_| d.kind.subject().is_some()),
            notes: d.notes.clone().filter(|_| d.kind == Kind::Notes),
            ..Spec::new(d.kind)
        };
        asks.push(Box::new(move |s: &mut AppState| {
            s.start_board_tool(BoardTool::Table(Box::new(spec)))
        }));
    }
    ui.data_mut(|x| x.insert_temp(id, d));
}

/// The placed tables, by kind: each opened alone, those of a kind together.
fn placed(
    ui: &mut egui::Ui,
    doc: &Document,
    i: &I18n,
    board: ObjectId,
    page: ObjectId,
    asks: &mut Vec<Ask>,
) {
    let tables: Vec<(ObjectId, Spec)> = bt::tables(doc, page)
        .into_iter()
        .filter_map(|g| Some((g.id, Spec::of(g)?)))
        .collect();
    for (g, spec) in &tables {
        let (g, kind) = (*g, spec.kind);
        ui.horizontal(|ui| {
            ui.label(i.tr(spec.label()));
            if ui.small_button(i.tr("Edit…")).clicked() {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.edit_board_tables(board, vec![g])
                }));
            }
            let first = tables.iter().find(|(_, s)| s.kind == kind);
            let several = tables.iter().filter(|(_, s)| s.kind == kind).count() > 1;
            if several
                && first.is_some_and(|(x, _)| *x == g)
                && ui.small_button(i.tr("Edit together…")).clicked()
            {
                asks.push(Box::new(move |s: &mut AppState| {
                    let all = s.chosen_board_tables(board, kind);
                    s.edit_board_tables(board, all)
                }));
            }
        });
    }
}

/// The raster (HDOC-034), one per drawing: placed from what is typed, then changed in place.
fn raster(
    ui: &mut egui::Ui,
    doc: &Document,
    i: &I18n,
    bg: Background,
    board: ObjectId,
    asks: &mut Vec<Ask>,
) {
    let id = egui::Id::unique(("harness_board_raster", board));
    let have = br::of_board(doc, board).map(Raster::of);
    let before = have
        .or_else(|| ui.data(|d| d.get_temp(id)))
        .unwrap_or_default();
    let mut r = before;
    egui::Grid::new("harness_raster_grid").show(ui, |ui| {
        for (label, v) in [
            ("X", &mut r.at.0),
            ("Y", &mut r.at.1),
            ("Width", &mut r.size.0),
            ("Height", &mut r.size.1),
        ] {
            let l = ui.label(i.tr(label));
            ui.add(egui::DragValue::new(v).suffix(" mm"))
                .labelled_by(l.id);
            ui.end_row();
        }
        for (label, v) in [("Columns", &mut r.columns), ("Rows", &mut r.rows)] {
            let l = ui.label(i.tr(label));
            ui.add(egui::DragValue::new(v).range(1..=200))
                .labelled_by(l.id);
            ui.end_row();
        }
        let l = ui.label(i.tr("Labels"));
        let of = |x| {
            br::Labels::ALL
                .iter()
                .find(|(l, _)| *l == x)
                .map_or("", |(_, n)| n)
        };
        egui::ComboBox::from_id_salt("harness_raster_labels")
            .selected_text(i.tr(of(r.labels)))
            .show_ui(ui, |ui| {
                for (x, n) in br::Labels::ALL {
                    ui.selectable_value(&mut r.labels, x, i.tr(n));
                }
            })
            .response
            .labelled_by(l.id);
        ui.end_row();
        let l = ui.label(i.tr("Alignment"));
        let of = |x| {
            br::Align::ALL
                .iter()
                .find(|(l, _)| *l == x)
                .map_or("", |(_, n)| n)
        };
        egui::ComboBox::from_id_salt("harness_raster_align")
            .selected_text(i.tr(of(r.align)))
            .show_ui(ui, |ui| {
                for (x, n) in br::Align::ALL {
                    ui.selectable_value(&mut r.align, x, i.tr(n));
                }
            })
            .response
            .labelled_by(l.id);
        ui.end_row();
    });
    check(ui, i, &mut r.reverse, "Reverse order");
    check(ui, i, &mut r.show_label, "Show labels");
    check(ui, i, &mut r.show_border, "Show border");
    egui::Grid::new("harness_raster_look").show(ui, |ui| {
        line_style(ui, i, bg, "Lines", &mut r.line);
        text_style(ui, i, bg, "Text", &mut r.text);
    });
    if have.is_none() {
        ui.data_mut(|d| d.insert_temp(id, r));
        if ui.button(i.tr("Place raster")).clicked() {
            asks.push(Box::new(move |s: &mut AppState| {
                s.start_board_tool(BoardTool::Raster(r))
            }));
        }
        return;
    }
    if r != before {
        asks.push(Box::new(move |s: &mut AppState| {
            s.board_tables(board, "Raster", |d, n| br::change(d, n, r))
        }));
    }
    if ui.button(i.tr("Remove raster")).clicked() {
        asks.push(Box::new(move |s: &mut AppState| {
            s.board_tables(board, "Remove raster", br::remove)
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::Checked;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    fn tables(h: &Harness<'_, Checked>, board: ObjectId) -> Vec<ObjectId> {
        let doc = h.state().project_doc().unwrap();
        let page = ObjectId::parse(doc.get(board).unwrap().text(nb::PAGE_KEY)).unwrap();
        bt::tables(doc, page).iter().map(|g| g.id).collect()
    }

    fn cells(h: &Harness<'_, Checked>, g: ObjectId) -> Vec<Vec<String>> {
        ht::of(h.state().project_doc().unwrap(), g).unwrap().cells
    }

    #[test]
    fn tables_of_a_kind_are_edited_together_and_one_keeps_what_was_not_touched() {
        // HDOC-023: columns, filter and look in the window, for several tables at once.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, board) = crate::harness_nailboard_ui::tests::with_nailboard(tmp.path());
        for y in [300.0, 200.0] {
            let spec = Spec::new(Kind::Harnesses);
            s.board_tables(board, "Place table", |d, n| {
                bt::place(d, n, &spec, seized_geom::pt(0.0, y))
            })
            .unwrap();
        }
        let all = s.chosen_board_tables(board, Kind::Harnesses);
        s.change_board_table(board, all[1], "Table settings", |x| {
            x.own = Some(Settings {
                title: "Second".into(),
                ..Settings::default()
            })
        })
        .unwrap();
        s.edit_board_tables(board, all).unwrap();
        let mut h = Harness::builder()
            .with_size([900.0, 900.0])
            .build_ui_state(|ui: &mut egui::Ui, s: &mut Checked| window(s, ui.ctx()), s);
        h.run();
        let click = |h: &mut Harness<'_, Checked>, l: &str| {
            h.get_by_label(l).click();
            h.run();
        };
        click(&mut h, "Columns");
        click(&mut h, "Part number");
        let t = tables(&h, board);
        assert_eq!(t.len(), 2);
        for g in &t {
            assert_eq!(cells(&h, *g)[0], ["Name", "Quantity"]);
            assert_eq!(cells(&h, *g).len(), 3);
        }
        let title = |h: &Harness<'_, Checked>, g: ObjectId| {
            ht::of(h.state().project_doc().unwrap(), g).unwrap().title
        };
        assert_eq!(title(&h, t[1]).as_deref(), Some("Second"));
        click(&mut h, "Table");
        click(&mut h, "Use title");
        assert_eq!((title(&h, t[0]), title(&h, t[1])), (None, None));
        click(&mut h, "Follow the display configuration");
        assert_eq!(title(&h, t[1]).as_deref(), Some("Wire harnesses"));
        assert_eq!(cells(&h, t[0])[0], ["Name", "Part number", "Quantity"]);
    }

    #[test]
    fn a_raster_is_placed_once_and_then_changed_in_place() {
        // HDOC-034.
        let tmp = tempfile::tempdir().unwrap();
        let (s, board) = crate::harness_nailboard_ui::tests::with_nailboard(tmp.path());
        let mut h = Harness::builder().with_size([500.0, 900.0]).build_ui_state(
            move |ui: &mut egui::Ui, s: &mut Checked| {
                let i = s.i18n.clone();
                let mut asks = Vec::new();
                let doc = s.project_doc().unwrap();
                raster(ui, doc, &i, Background::White, board, &mut asks);
                for a in asks {
                    a(s).unwrap();
                }
            },
            s,
        );
        h.run();
        h.get_by_label("Place raster").click();
        h.run();
        let page = h.state().board_page(board).unwrap();
        let at = seized_geom::pt(30.0, 40.0);
        h.state_mut().pick_with(page, at, 1.0, false).unwrap();
        h.run();
        let of = |h: &Harness<'_, Checked>| {
            br::of_board(h.state().project_doc().unwrap(), board).map(Raster::of)
        };
        let placed = Raster {
            at: (30.0, 40.0),
            ..Raster::default()
        };
        assert_eq!(of(&h), Some(placed));
        assert!(
            h.query_by_label("Place raster").is_none(),
            "one per drawing"
        );
        h.get_by_label("Show labels").click();
        h.run();
        assert!(!of(&h).unwrap().show_label);
        h.get_by_label("Remove raster").click();
        h.run();
        assert_eq!(of(&h), None);
    }
}
