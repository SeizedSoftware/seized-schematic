//! Formula fields with content assist (T11.26, spec ECC-035): Ctrl+Space in a formula field
//! lists what may follow the cursor (`seized_core::config_assist`); the arrow keys choose,
//! Enter, Tab or a click inserts, Escape or a click elsewhere closes.

use seized_core::config_assist::{self as assist, Completion, Place};
use seized_core::object::Document;

use crate::code_editor::{self, Colours, Language, Look};
use crate::i18n::I18n;

/// The open proposal list of one field.
#[derive(Clone, Default)]
struct Open {
    completion: Completion,
    /// The cursor's byte offset when the list opened.
    cursor: usize,
    chosen: usize,
}

/// What the formula fields of a view share: the model they are about, the language and the
/// colours of code (ECA-022).
#[derive(Clone, Copy)]
pub(crate) struct Fields<'a> {
    pub i: &'a I18n,
    pub doc: &'a Document,
    pub colours: Colours,
}

/// The proposal list of a text field and the keys pressed for it. The keys are taken before
/// the field sees them: Enter would end the edit.
pub(crate) struct Assist {
    id: egui::Id,
    open: Option<Open>,
    down: bool,
    up: bool,
    take: bool,
    close: bool,
    ask: bool,
}

impl Assist {
    /// Takes the keys of text field `id` that are the list's.
    pub(crate) fn keys(ui: &egui::Ui, id: egui::Id, enabled: bool) -> Assist {
        let open: Option<Open> = ui.data(|d| d.get_temp(id.with("config_assist")));
        let focused = ui.memory(|m| m.has_focus(id));
        let none = egui::Modifiers::NONE;
        let mut a = Assist {
            id,
            open,
            down: false,
            up: false,
            take: false,
            close: false,
            ask: false,
        };
        if focused {
            ui.input_mut(|i| {
                if a.open.is_some() {
                    a.down = i.consume_key(none, egui::Key::ArrowDown);
                    a.up = i.consume_key(none, egui::Key::ArrowUp);
                    a.take = i.consume_key(none, egui::Key::Enter)
                        || i.consume_key(none, egui::Key::Tab);
                    a.close = i.consume_key(none, egui::Key::Escape);
                }
                a.ask = enabled && i.consume_key(egui::Modifiers::CTRL, egui::Key::Space);
            });
        }
        a
    }

    /// Shows the list below the cursor of the field drawn as `out` and puts what is chosen
    /// into `text`; true when it did.
    pub(crate) fn list(
        self,
        ui: &egui::Ui,
        text: &mut String,
        out: &egui::text_edit::TextEditOutput,
        doc: &Document,
        at: &Place,
    ) -> bool {
        let Assist {
            id,
            mut open,
            down,
            up,
            take,
            close,
            ask,
        } = self;
        let key = id.with("config_assist");
        let field = out.response.response.rect;
        let cursor = out.cursor_range.map(|r| r.primary);
        if ask && let Some(c) = cursor {
            let c = byte_offset(text, c.index.0);
            let completion = assist::complete(doc, at, &text[..c]);
            open = (!completion.items.is_empty()).then_some(Open {
                completion,
                cursor: c,
                chosen: 0,
            });
        }
        if close {
            open = None;
        }
        let mut insert = None;
        if let Some(o) = open.as_mut() {
            let n = o.completion.items.len();
            if down {
                o.chosen = (o.chosen + 1) % n;
            }
            if up {
                o.chosen = (o.chosen + n - 1) % n;
            }
            if take {
                insert = Some(o.chosen);
            }
            // Below the row the cursor is in; a long text may be scrolled past the field.
            let below = cursor
                .map(|c| out.galley.pos_from_cursor(c).max.y + out.galley_pos.y)
                .map_or(field.bottom(), |y| y.clamp(field.top(), field.bottom()));
            let list = egui::Area::new(key.with("list"))
                .fixed_pos(egui::pos2(field.left(), below))
                .order(egui::Order::Foreground)
                .show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(240.0)
                            .show(ui, |ui| {
                                for (k, item) in o.completion.items.iter().enumerate() {
                                    let r = ui.selectable_label(k == o.chosen, &item.label);
                                    if k == o.chosen && (down || up) {
                                        r.scroll_to_me(None);
                                    }
                                    if r.clicked() {
                                        insert = Some(k);
                                    }
                                }
                            });
                    });
                });
            // A press anywhere but the field and the list closes it.
            let pressed_away = ui.input(|i| {
                i.pointer.any_pressed()
                    && i.pointer
                        .interact_pos()
                        .is_some_and(|p| !list.response.rect.contains(p) && !field.contains(p))
            });
            if pressed_away && insert.is_none() {
                open = None;
            }
        }
        let mut inserted = false;
        if let Some(k) = insert
            && let Some(o) = open.take()
        {
            let item = &o.completion.items[k];
            let end = o.cursor.min(text.len());
            let start = o.completion.start.min(end);
            text.replace_range(start..end, &item.insert);
            // The cursor goes behind what was inserted, the field keeps the focus.
            let at = text[..start + item.insert.len()].chars().count();
            let mut s = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
            s.cursor.set_char_range(Some(egui::text::CCursorRange::one(
                egui::text::CCursor::new(at),
            )));
            s.store(ui.ctx(), id);
            ui.memory_mut(|m| m.request_focus(id));
            inserted = true;
        }
        ui.data_mut(|d| match open {
            Some(o) => {
                d.insert_temp(key, o);
            }
            None => d.remove::<Open>(key),
        });
        inserted
    }
}

impl Fields<'_> {
    /// A one-line formula field over `text`, `width` wide, editable when `enabled`, with
    /// colours, marked brackets and content assist for a formula standing at `at`; F2 or the
    /// button beside it opens the formula editor (ECM-016). `salt` tells the field apart from
    /// its neighbours.
    pub(crate) fn formula(
        &self,
        ui: &mut egui::Ui,
        salt: impl std::hash::Hash + std::fmt::Debug,
        text: &mut String,
        width: f32,
        enabled: bool,
        at: &Place,
    ) -> egui::Response {
        let id = ui.make_persistent_id(salt);
        ui.horizontal(|ui| {
            let focused = ui.memory(|m| m.has_focus(id));
            let assist = Assist::keys(ui, id, enabled);
            let mut ask_editor = focused
                && enabled
                && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F2));
            let cursor = egui::text_edit::TextEditState::load(ui.ctx(), id)
                .filter(|_| focused)
                .and_then(|s| s.cursor.char_range())
                .map(|r| r.primary.index.0);
            let mut layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, _: f32| {
                let t = buf.as_str();
                // A fixed value is no code: `Pump (2)` keeps its text plain.
                let mut job = if seized_core::config_formula::is_formula(t) {
                    code_editor::highlight(ui, t, Language::Formula, self.colours, cursor)
                } else {
                    let v = ui.visuals();
                    let color = v.override_text_color.unwrap_or(v.text_color());
                    let font = egui::TextStyle::Body.resolve(ui.style());
                    egui::text::LayoutJob::simple_singleline(t.into(), font, color)
                };
                job.wrap.max_width = f32::INFINITY;
                ui.fonts_mut(|f| f.layout_job(job))
            };
            // Its width at once: a table cell growing with it settles only after many frames.
            let out = crate::widgets::text_field(text, width)
                .id(id)
                .interactive(enabled)
                .layouter(&mut layouter)
                .show(ui);
            assist.list(ui, text, &out, self.doc, at);
            let mut response = out.response.response;
            if response.has_focus() && out.cursor_range.map(|r| r.primary.index.0) != cursor {
                // The bracket marks follow the cursor.
                ui.request_repaint();
            }
            if enabled {
                ask_editor |= ui
                    .small_button("…")
                    .on_hover_text(self.i.tr("Formula editor (F2)"))
                    .clicked();
            }
            let key = id.with("formula_editor");
            if ask_editor {
                ui.data_mut(|d| d.insert_temp(key, text.clone()));
                response.surrender_focus();
            }
            if self.editor(ui, key, text, at) {
                response.mark_changed();
            }
            response
        })
        .inner
    }

    /// The formula editor (ECM-016) over `text`, while open: the code editor with content
    /// assist, search and replace and undo and redo. True when OK put a changed text in.
    fn editor(&self, ui: &egui::Ui, key: egui::Id, text: &mut String, at: &Place) -> bool {
        let Some(mut buf) = ui.data(|d| d.get_temp::<String>(key)) else {
            return false;
        };
        let i = self.i;
        let window = key.with("window");
        crate::help::name_dialog(ui.ctx(), window, "formula_editor");
        let mut done = None;
        egui::Modal::new(window).show(ui.ctx(), |ui| {
            ui.set_width(720.0);
            ui.heading(i.tr("Formula editor"));
            let look = Look {
                language: Language::Formula,
                colours: self.colours,
                assist: Some((self.doc, at)),
            };
            code_editor::show(ui, i, key.with("text"), &mut buf, "Formula", look);
            // What is wrong with it, while it is typed.
            if seized_core::config_formula::is_formula(&buf)
                && let Err(e) = seized_core::config_formula::parse(&buf)
            {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            done = crate::app::ok_cancel(ui, i, "OK");
        });
        match done {
            None => {
                ui.data_mut(|d| d.insert_temp(key, buf));
                false
            }
            Some(ok) => {
                ui.data_mut(|d| d.remove::<String>(key));
                let changed = ok && *text != buf;
                if changed {
                    *text = buf;
                }
                changed
            }
        }
    }
}

/// The byte offset of character index `chars` in `s`.
fn byte_offset(s: &str, chars: usize) -> usize {
    s.char_indices().nth(chars).map_or(s.len(), |(k, _)| k)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;

    fn fields<'a>(i: &'a I18n, doc: &'a Document) -> Fields<'a> {
        Fields {
            i,
            doc,
            colours: Colours::default(),
        }
    }

    #[test]
    fn character_positions_become_byte_offsets() {
        assert_eq!(byte_offset("=§A.", 2), 3);
        assert_eq!(byte_offset("=mc.", 9), 4);
    }

    #[test]
    fn the_formula_editor_changes_the_field() {
        // ECM-016: a modal editor with search and replace and undo; OK takes the text into
        // the field, which hands it over as if typed, Cancel leaves it.
        let (i, doc) = (I18n::new("en"), Document::new());
        let mut h = egui_kittest::Harness::<(String, u32)>::builder()
            .with_size(egui::vec2(900.0, 700.0))
            .build_ui_state(
                |ui: &mut egui::Ui, (text, stored): &mut (String, u32)| {
                    let l = ui.label("Value");
                    if crate::widgets::kept(ui, "k", text, |ui, t| {
                        fields(&i, &doc)
                            .formula(ui, "f", t, 200.0, true, &Place::default())
                            .labelled_by(l.id)
                    }) {
                        *stored += 1;
                    }
                },
                ("=$A + $A".to_string(), 0),
            );
        h.run();
        let open = |h: &mut egui_kittest::Harness<'_, (String, u32)>| {
            h.get_by_label("…").click();
            h.run();
            assert!(h.query_by_label("Formula editor").is_some());
        };
        open(&mut h);
        for (field, text) in [("Find", "$A"), ("Replace with", "$B")] {
            let f = h.get_by_role_and_label(egui::accesskit::Role::TextInput, field);
            f.focus();
            f.type_text(text);
            h.run();
        }
        h.get_by_label("Replace all").click();
        h.run();
        assert_eq!(h.state().0, "=$A + $A", "not before OK");
        h.get_by_label("OK").click();
        h.run();
        assert_eq!(*h.state(), ("=$B + $B".to_string(), 1));
        open(&mut h);
        h.get_by_label("Replace all").click();
        h.run();
        h.get_by_label("Cancel").click();
        h.run();
        assert_eq!(*h.state(), ("=$B + $B".to_string(), 1));
        assert!(h.query_by_label("Formula editor").is_none());
    }

    #[test]
    fn ctrl_space_lists_and_enter_inserts() {
        // ECC-035: Ctrl+Space opens the list for the word at the cursor, the arrow keys
        // choose, Enter inserts in the word's place.
        let (i, doc) = (I18n::new("en"), Document::new());
        let mut h = egui_kittest::Harness::<String>::builder()
            .with_size(egui::vec2(400.0, 400.0))
            .build_ui_state(
                |ui: &mut egui::Ui, text: &mut String| {
                    let l = ui.label("Formula");
                    fields(&i, &doc)
                        .formula(ui, "f", text, 200.0, true, &Place::default())
                        .labelled_by(l.id);
                },
                "=1 + re".to_string(),
            );
        h.run();
        let field = h.get_by_role(egui::accesskit::Role::TextInput);
        field.focus();
        h.run();
        // The cursor goes to the end of the text, as a click there would put it.
        h.key_press(egui::Key::End);
        h.run();
        h.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::Space);
        h.run();
        assert!(
            h.query_by_label("ref(absName)").is_some(),
            "the list is open"
        );
        assert!(
            h.query_by_label("if").is_none(),
            "narrowed to the word typed"
        );
        h.key_press(egui::Key::Enter);
        h.run();
        assert_eq!(h.state(), "=1 + ref(");
        assert!(
            h.query_by_label("ref(absName)").is_none(),
            "the list closed"
        );
    }
}
