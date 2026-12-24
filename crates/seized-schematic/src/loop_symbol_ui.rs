//! The symbols of PCT loops (T14.22, ADR-0114; spec PRE-044, PRE-054): placed from the symbol
//! selection, the insert center or the navigator, and the symbol data tab, where the PCT
//! type of a placed loop is changed.

use eframe::egui;
use seized_core::command::Change;
use seized_core::format::Choice;
use seized_core::object::{Document, Object, ObjectId};
use seized_core::pct::{self, Implementation, Site};
use seized_core::project_symbols as ps;
use seized_core::segment_graphics as graphics;
use seized_core::segments::{self as sg, Basic};
use seized_core::symbol::Variant;
use seized_core::value::Value;

use crate::i18n::I18n;
use crate::segment_dialog_ui::{Choosing, Over, Pick, SegmentDialog};
use crate::state::AppState;
use crate::tools::{BoxKind, Tool};

/// The symbol a loop is placed with: its library and the PCT type it draws.
#[derive(Debug, Clone, PartialEq)]
pub struct LoopSymbol {
    pub library: String,
    pub pct_type: (Implementation, Site),
}

impl LoopSymbol {
    /// Symbol `number` of `library`, when it draws a PCT type.
    fn of(doc: &Document, library: &str, number: u32) -> Option<LoopSymbol> {
        let s = seized_core::component::symbol(doc, library, number)?;
        Some(LoopSymbol {
            library: library.to_string(),
            pct_type: pct::type_of_number(s.pct_type?)?,
        })
    }

    /// Gives segment `id` this symbol's PCT type.
    fn type_changes(&self, id: ObjectId) -> [Change; 2] {
        let (implementation, site) = self.pct_type;
        [
            Change::set(
                id,
                pct::IMPLEMENTATION_KEY,
                Value::Int(implementation.code()),
            ),
            Change::set(id, pct::SITE_KEY, Value::Int(site.code())),
        ]
    }
}

/// Whether `o` is a PCT loop or loop function.
fn is_loop(doc: &Document, o: &Object) -> bool {
    pct::is_loop(doc, o) || pct::is_loop_function(doc, o)
}

/// Whether the PCT type of segment `o` is only changed with its symbol: it is placed (PRE-044).
pub fn type_is_fixed(doc: &Document, o: &Object) -> bool {
    is_loop(doc, o) && !graphics::placements_of(doc, o.id).is_empty()
}

impl AppState {
    /// Places loops with symbol `number` of `library` when that is a PCT loop's (PRE-044): the
    /// loop `existing`, else a new one. Whether it was.
    pub(crate) fn start_loop_symbol(
        &mut self,
        library: &str,
        number: u32,
        existing: &[ObjectId],
    ) -> Result<bool, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let Some(symbol) = LoopSymbol::of(doc, library, number) else {
            return Ok(false);
        };
        let existing = existing.first().copied();
        if existing.is_some_and(|id| doc.get(id).is_none_or(|o| !is_loop(doc, o))) {
            return Err("This symbol places PCT loops only".into());
        }
        if !self.selected_page.is_some_and(|p| self.is_pid_page(p)) {
            return Err("PCT loops are placed on P&I diagram pages".into());
        }
        self.loop_symbol = Some(symbol);
        self.start_loop_tool(existing);
        Ok(true)
    }

    fn start_loop_tool(&mut self, existing: Option<ObjectId>) {
        self.start_tool(Tool::PlaceBox {
            kind: BoxKind::Loop,
            first: None,
            existing,
        });
    }

    /// Places loop `id` on a P&I page with the symbol of its PCT type; whether it is one.
    pub(crate) fn start_loop_box(&mut self, id: ObjectId) -> bool {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return false;
        };
        let on_pid = self.selected_page.is_some_and(|p| self.is_pid_page(p));
        if !on_pid || doc.get(id).is_none_or(|o| !is_loop(doc, o)) {
            return false;
        }
        self.loop_symbol = None;
        self.start_loop_tool(Some(id));
        true
    }

    /// Backspace while a loop is on the cursor: the symbols of PCT loops (PRE-044).
    pub(crate) fn loop_symbols_dialog(&self) -> Option<crate::symbol_select_ui::SymbolDialog> {
        let Tool::PlaceBox {
            kind: BoxKind::Loop,
            existing,
            ..
        } = &self.tools.active
        else {
            return None;
        };
        Some(crate::symbol_select_ui::SymbolDialog {
            existing: existing.iter().copied().collect(),
            loops: true,
            ..Default::default()
        })
    }

    /// A loop drawn as `shape` on `page`: the one on the cursor, or a new one. It stays on
    /// the cursor for further placements until the command is cancelled (PRE-044).
    pub(crate) fn insert_loop(
        &mut self,
        page: ObjectId,
        shape: seized_geom::Shape,
        existing: Option<ObjectId>,
    ) -> Result<(), String> {
        let Some(id) = existing else {
            let symbol = self.loop_symbol.clone();
            self.draw_segment(crate::preplanning_ui::Drawn {
                page,
                shape,
                basic: Basic::PctLoop,
                parent: None,
            })?;
            self.loop_symbol = symbol;
            return Ok(());
        };
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut changes = graphics::place(doc, id, page, shape)?;
        self.with_loop_symbol(id, &mut changes);
        let label = self.i18n.tr("Place segment").to_string();
        self.commit_on_page(page, label, changes)?;
        self.start_loop_tool(Some(id));
        Ok(())
    }

    /// Gives segment `id` and its placement inserted by `changes` the symbol on the cursor.
    pub(crate) fn with_loop_symbol(&self, id: ObjectId, changes: &mut Vec<Change>) {
        let Some(symbol) = &self.loop_symbol else {
            return;
        };
        for c in changes.iter_mut() {
            if let Change::Insert(o) = c
                && graphics::is(o)
            {
                o.props
                    .insert_raw(pct::LIBRARY_KEY, 0, Value::Text(symbol.library.clone()));
            }
        }
        changes.extend(symbol.type_changes(id));
    }

    /// After a new loop was placed: it stays on the cursor.
    pub(crate) fn keep_loop(&mut self, id: ObjectId) {
        self.start_loop_tool(Some(id));
    }

    /// The structure segments a loop can go below, with their full designations (PRE-054).
    pub(crate) fn structures_for(&self, basic: Basic) -> Vec<(ObjectId, String)> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        let mut out: Vec<(ObjectId, String)> = sg::list_rows(doc, &|o| {
            sg::basic_of(doc, o) == Some(Basic::StructureSegment)
        })
        .into_iter()
        .filter(|id| !self.basic_below(*id, basic).is_empty())
        .filter_map(|id| Some((id, sg::full_designation(doc, doc.get(id)?))))
        .collect();
        out.sort_by(|a, b| a.1.cmp(&b.1));
        out
    }

    /// The definitions of kind `basic` that may go below `parent`.
    pub(crate) fn basic_below(&self, parent: ObjectId, basic: Basic) -> Vec<String> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        self.definitions_below(parent)
            .into_iter()
            .filter(|n| {
                sg::definition(doc, n).is_some_and(|o| sg::Definition::of(o).basic() == basic)
            })
            .collect()
    }
}

/// The project's symbols of PCT loops: copy, library, number, name.
pub(crate) fn project_symbols(doc: &Document) -> Vec<(ObjectId, String, u32, String)> {
    let mut out = Vec::new();
    for lib in ps::libraries(doc) {
        let mut own: Vec<_> = doc
            .children(lib.id)
            .filter(|o| o.class == ps::SYMBOL_CLASS)
            .filter_map(|o| Some((o.id, ps::parsed(o)?)))
            .filter(|(_, s)| s.pct_type.is_some() && !s.prevent_placement)
            .map(|(id, s)| (id, lib.name.clone(), s.number, s.name.clone()))
            .collect();
        own.sort_by_key(|(_, _, n, _)| *n);
        out.extend(own);
    }
    out
}

/// Takes symbol copy `id`: its library for the placement, its PCT type for the loop.
pub(crate) fn choose(state: &AppState, d: &mut SegmentDialog, id: ObjectId) {
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return;
    };
    let found = project_symbols(doc).into_iter().find(|s| s.0 == id);
    if let Some(symbol) = found.and_then(|(_, lib, n, _)| LoopSymbol::of(doc, &lib, n)) {
        d.draft.apply(symbol.type_changes(d.id));
        d.symbol_library = Some(symbol.library);
    }
}

/// The symbol data tab (PRE-044): the symbol with its selection and preview, and the
/// implementation and activation site, which choose among the library's symbols.
pub(crate) fn tab_ui(ui: &mut egui::Ui, i: &I18n, d: &mut SegmentDialog) {
    let (Some(o), Some(library)) = (d.segment(), d.symbol_library.clone()) else {
        return;
    };
    let mut t = pct::pct_type(o);
    let doc = d.draft.doc();
    let symbol = pct::symbol(doc, &library, t);
    ui.strong(i.tr("Symbol (graphic)"));
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Number / name"));
        let mut text = match &symbol {
            Some(s) => format!("{} / {}", s.number, i.tr(&s.name)),
            None => format!("{} / {}", pct::symbol_number(t), type_text(i, t)),
        };
        ui.add_enabled(
            false,
            egui::TextEdit::singleline(&mut text).desired_width(320.0),
        )
        .labelled_by(l.id);
        let more = ui.small_button("…");
        if more.on_hover_text(i.tr("Select a symbol")).clicked() {
            d.over = Some(Over::List(Choosing::LoopSymbol, Pick::default()));
        }
    });
    ui.horizontal(|ui| {
        ui.label(i.tr("Symbol library"));
        ui.label(&library);
    });
    let (rect, _) = ui.allocate_exact_size(egui::vec2(120.0, 120.0), egui::Sense::hover());
    let area = seized_geom::Rect::from_corners(
        seized_geom::Point::new(0.0, 0.0),
        seized_geom::Point::new(10.0, 10.0),
    );
    let drawn = Variant {
        shapes: pct::drawn_symbol(doc, &library, t, &area),
        labels: Vec::new(),
        points: Vec::new(),
        texts: Vec::new(),
        contact_image: None,
    };
    crate::symbol_select_ui::paint_variant(ui, &ui.painter_at(rect), rect, &drawn);
    let before = t;
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.strong(i.tr("Implementation"));
            for x in Implementation::ALL {
                ui.radio_value(&mut t.0, *x, i.tr(x.name()));
            }
        });
        ui.add_space(24.0);
        ui.vertical(|ui| {
            ui.strong(i.tr("Activation site"));
            for x in Site::ALL {
                ui.radio_value(&mut t.1, *x, i.tr(x.name()));
            }
        });
    });
    if t != before {
        let symbol = LoopSymbol {
            library,
            pct_type: t,
        };
        d.draft.apply(symbol.type_changes(d.id));
    }
}

/// The name of PCT type `t` in the user's language.
fn type_text(i: &I18n, t: (Implementation, Site)) -> String {
    format!("{}, {}", i.tr(t.0.name()), i.tr(t.1.name()))
}

/// The matrix cell a symbol draws (PRE-044), in the symbol's properties.
pub(crate) fn type_choice(ui: &mut egui::Ui, i: &I18n, number: &mut Option<u32>) {
    let l = ui.label(i.tr("PCT type"));
    let shown = |n: Option<u32>| match n.and_then(pct::type_of_number) {
        Some(t) => type_text(i, t),
        None => i.tr("None").to_string(),
    };
    egui::ComboBox::from_id_salt("symbol_pct_type")
        .selected_text(shown(*number))
        .show_ui(ui, |ui| {
            for n in std::iter::once(None).chain((1..=20).map(Some)) {
                ui.selectable_value(number, n, shown(n));
            }
        })
        .response
        .on_hover_text(i.tr("PCT loops of this type are placed with the symbol"))
        .labelled_by(l.id);
}
