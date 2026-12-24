//! The component navigator as a chooser of library parts (spec HPRT-010, HPRT-011, HPRT-022,
//! HPRT-034): wherever a part of the harness library refers to others, they are picked here
//! by category, search text and tag, never by a number typed.

use eframe::egui;
use seized_core::harness_cable_map as cm;
use seized_core::harness_library::{self as hl, ItemType};
use seized_core::harness_part_extras::LinkKind;
use seized_core::harness_part_logic::InsertKind;
use seized_core::harness_paths::EndSide;
use seized_core::object::{Document, Object, ObjectId};
use seized_core::parts::Part;

use crate::harness_finder_ui::{Finder, Offer};
use crate::harness_library_ui::Ask;
use crate::i18n::I18n;
use crate::state::AppState;

/// What the parts are chosen for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// Accessories or alternatives of a part, or members of an accessory list.
    Link(ObjectId, LinkKind),
    /// Crimp applicators of a wire terminal.
    Applicator(ObjectId),
    /// The object a cable carries at an end.
    CableEnd(ObjectId, EndSide),
    /// The item placed in the 3D window of an assembly or device (HLIB-053).
    Insert(ObjectId, InsertKind),
    /// The wire symbol of the display configuration being edited (HPRT-039).
    WireSymbol,
    /// The symbol of the decoration being edited (HDOC-016).
    Decoration,
    /// The header, border, nail or symbol placed on a 2D document with a click, beside a
    /// control point it is bound to when so chosen (HPRT-038, HDOC-029).
    Drawing(ObjectId, bool),
    /// Bookmarks of the user's (HPRJ-030).
    Bookmark,
}

impl Purpose {
    fn title(self) -> &'static str {
        match self {
            Purpose::Link(_, LinkKind::Alternative) => "Add alternative parts",
            Purpose::Link(..) => "Add accessories",
            Purpose::Applicator(_) => "Add crimp applicators",
            Purpose::CableEnd(..) => "Choose the connectable object",
            Purpose::Insert(_, kind) => kind.label(),
            Purpose::WireSymbol => "Choose the wire symbol",
            Purpose::Decoration => "Choose the symbol",
            Purpose::Drawing(..) => "Place 2D drawing",
            Purpose::Bookmark => "Add bookmarks",
        }
    }

    /// Whether only one part can be chosen.
    fn single(self) -> bool {
        !matches!(
            self,
            Purpose::Link(..) | Purpose::Applicator(_) | Purpose::Bookmark
        )
    }

    /// Whether `o` may be chosen.
    fn offers(self, doc: &Document, o: &Object) -> bool {
        let Some(t) = hl::item_type(o) else {
            return false;
        };
        match self {
            Purpose::Link(owner, LinkKind::Alternative) => {
                o.id != owner && doc.get(owner).and_then(hl::item_type) == Some(t)
            }
            Purpose::Link(owner, _) => {
                o.id != owner && !matches!(t, ItemType::DrawingHeader | ItemType::DrawingBorder)
            }
            Purpose::Bookmark => true,
            Purpose::Applicator(_) => t == ItemType::CrimpApplicator,
            Purpose::Insert(host, kind) => o.id != host && kind.allows(t),
            Purpose::WireSymbol => t == ItemType::WireSymbol && drawn(doc, o),
            Purpose::Decoration | Purpose::Drawing(..) => {
                use ItemType::*;
                let sheet = matches!(t, DrawingHeader | DrawingBorder);
                let symbol = matches!(t, Part | ConnectorHousing | Backshell | Nail | Symbol2d);
                (symbol || sheet && self != Purpose::Decoration) && drawn(doc, o)
            }
            Purpose::CableEnd(cable, _) => doc
                .get(cable)
                .and_then(hl::item_type)
                .is_some_and(|c| cm::may_carry(doc, c, o)),
        }
    }
}

/// Whether the 2D window of `o` has a drawing to place.
fn drawn(doc: &Document, o: &Object) -> bool {
    use seized_core::harness_window2d as w2;
    w2::default_window(doc, o.id, w2::Use::Nailboard)
        .is_some_and(|(w, _)| !seized_core::graphics::elements(doc, w.id).is_empty())
}

/// The open chooser.
#[derive(Debug, Default)]
pub struct Chooser {
    pub purpose: Option<Purpose>,
    pub finder: Finder,
    pub chosen: Vec<ObjectId>,
}

impl Chooser {
    pub fn new(purpose: Purpose) -> Chooser {
        Chooser {
            purpose: Some(purpose),
            ..Chooser::default()
        }
    }

    /// The parts offered now, by part number.
    #[cfg(test)]
    pub fn offered(&self, state: &AppState) -> Vec<ObjectId> {
        let Some(purpose) = self.purpose else {
            return Vec::new();
        };
        let offer = Offer {
            takes: &|d, o| purpose.offers(d, o),
            selected: &|_| false,
        };
        self.finder.found(state, &offer)
    }
}

impl AppState {
    /// Refers to the parts `ids` for `purpose`, one after the other.
    pub fn refer_to_parts(&mut self, purpose: Purpose, ids: &[ObjectId]) -> Result<(), String> {
        for id in ids {
            let (number, variant) = {
                let o = self.library_doc()?.get(*id).ok_or("No such part")?;
                (Part(o).number().to_string(), Part(o).variant().to_string())
            };
            match purpose {
                Purpose::Link(owner, kind) => {
                    let amount = if kind == LinkKind::Accessory { "1" } else { "" };
                    self.add_harness_link(owner, kind, &number, &variant, amount)?;
                }
                Purpose::Insert(_, kind) => self.start_window3d_insert(kind, &number, &variant)?,
                Purpose::Applicator(terminal) => self.add_terminal_applicator(terminal, &number)?,
                Purpose::CableEnd(cable, side) => {
                    self.set_cable_end(cable, side, Some((&number, &variant)))?;
                }
                Purpose::WireSymbol => self.set_display_symbol(&number, &variant, false)?,
                Purpose::Decoration => self.set_display_symbol(&number, &variant, true)?,
                Purpose::Drawing(board, bind) => {
                    self.start_placing_drawing(board, &number, &variant, bind)?;
                }
                Purpose::Bookmark => self.add_harness_bookmarks(&[(number, variant)])?,
            }
        }
        Ok(())
    }
}

impl AppState {
    /// Opens the chooser over the project's own windows: what is chosen there comes from the
    /// open harness library.
    pub fn choose_part(&mut self, purpose: Purpose) -> Result<(), String> {
        self.library_doc()?;
        self.part_chooser = Some(Chooser::new(purpose));
        Ok(())
    }
}

/// The chooser [`AppState::choose_part`] opened.
pub fn project_window(state: &mut AppState, ctx: &egui::Context) {
    let mut chooser = state.part_chooser.take();
    let (i, mut ask) = (state.i18n.clone(), None);
    window(state, ctx, &i, &mut chooser, &mut ask);
    state.part_chooser = chooser;
    if let Some(Err(e)) = ask.map(|a: Ask| a(state)) {
        state.report_error(e);
    }
}

/// The chooser's window, while one is open.
pub fn window(
    state: &mut AppState,
    ctx: &egui::Context,
    i: &I18n,
    chooser: &mut Option<Chooser>,
    ask: &mut Option<Ask>,
) {
    let Some(mut c) = chooser.take() else {
        return;
    };
    let Some(purpose) = c.purpose else { return };
    let mut open = true;
    let mut ok = false;
    let mut asks: Vec<Ask> = Vec::new();
    egui::Window::new(i.tr("Component navigator"))
        .id(egui::Id::unique("harness_part_chooser"))
        .open(&mut open)
        .default_size([860.0, 520.0])
        .show(ctx, |ui| {
            ui.strong(i.tr(purpose.title()));
            egui::Panel::bottom("harness_chooser_buttons").show(ui, |ui| {
                ui.horizontal(|ui| {
                    ok = ui
                        .add_enabled(!c.chosen.is_empty(), egui::Button::new(i.tr("OK")))
                        .clicked();
                });
            });
            egui::CentralPanel::default().show(ui, |ui| {
                let chosen = c.chosen.clone();
                let offer = Offer {
                    takes: &|d, o| purpose.offers(d, o),
                    selected: &|o| chosen.contains(&o.id),
                };
                let Some(p) =
                    crate::harness_finder_ui::show(state, ui, i, &mut c.finder, &offer, &mut asks)
                else {
                    return;
                };
                let several = !purpose.single() && ui.input(|k| k.modifiers.command);
                if !several {
                    c.chosen = vec![p.id];
                } else if c.chosen.contains(&p.id) {
                    c.chosen.retain(|x| *x != p.id);
                } else {
                    c.chosen.push(p.id);
                }
                ok |= p.double;
            });
        });
    for a in asks {
        if let Err(e) = a(state) {
            state.report_error(e);
        }
    }
    if ok && !c.chosen.is_empty() {
        let ids = c.chosen;
        *ask = Some(Box::new(move |s: &mut AppState| {
            s.refer_to_parts(purpose, &ids)
        }));
    } else if open {
        *chooser = Some(c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_part::NewItem;
    use seized_core::harness_part_extras as px;

    #[test]
    fn only_fitting_parts_are_offered_and_taken() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        let mut make = |t: ItemType, n: &str| {
            let data = NewItem {
                number: n.into(),
                category: t.label().into(),
                ..NewItem::default()
            };
            s.create_harness_item(t, &data).unwrap()
        };
        let a = make(ItemType::Connector, "C-1");
        let b = make(ItemType::Connector, "C-2");
        let terminal = make(ItemType::WireTerminal, "T-1");
        let tool = make(ItemType::CrimpApplicator, "A-1");
        let cable = make(ItemType::Cable, "CAB-1");
        // HPRT-010: alternatives are of the part's own type, and never the part itself.
        let c = Chooser::new(Purpose::Link(a, LinkKind::Alternative));
        assert_eq!(c.offered(&s), [b]);
        let c = Chooser::new(Purpose::Applicator(terminal));
        assert_eq!(c.offered(&s), [tool]);
        let mut c = Chooser::new(Purpose::CableEnd(cable, EndSide::A));
        assert_eq!(c.offered(&s), [a, b]);
        c.finder.query.search = "c-2".into();
        assert_eq!(c.offered(&s), [b]);
        s.refer_to_parts(c.purpose.unwrap(), &[b]).unwrap();
        s.refer_to_parts(Purpose::Applicator(terminal), &[tool])
            .unwrap();
        s.refer_to_parts(Purpose::Link(a, LinkKind::Accessory), &[terminal])
            .unwrap();
        let doc = s.library_doc().unwrap();
        assert_eq!(
            cm::end_object(doc.get(cable).unwrap(), EndSide::A),
            Some(("C-2".into(), String::new()))
        );
        let l = px::links(doc, a, LinkKind::Accessory);
        assert_eq!(l[0].text(px::LINK_AMOUNT_KEY), "1");
    }
}
