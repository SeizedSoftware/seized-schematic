//! Formula fields with content assist (T11.26, spec ECC-035): Ctrl+Space in a formula field
//! lists what may follow the cursor (`seized_core::config_assist`); the arrow keys choose,
//! Enter, Tab or a click inserts, Escape or a click elsewhere closes.

use seized_core::config_assist::{self as assist, Completion};
use seized_core::object::{Document, ObjectId};

/// The open proposal list of one field.
#[derive(Clone, Default)]
struct Open {
    completion: Completion,
    /// The cursor's byte offset when the list opened.
    cursor: usize,
    chosen: usize,
}

/// A one-line formula field over `text`, `width` wide, editable when `enabled`, with content
/// assist evaluated on component `this` (none: the formula has no component to evaluate on,
/// as in a class's editor). `salt` tells the field apart from its neighbours.
pub(crate) fn formula_field(
    ui: &mut egui::Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    text: &mut String,
    width: f32,
    enabled: bool,
    doc: &Document,
    this: Option<ObjectId>,
) -> egui::Response {
    let id = ui.make_persistent_id(salt);
    let key = id.with("config_assist");
    let mut open: Option<Open> = ui.data(|d| d.get_temp(key));
    let focused = ui.memory(|m| m.has_focus(id));
    // The list's keys are taken before the field sees them: Enter would end the edit.
    let none = egui::Modifiers::NONE;
    let (down, up, take, close) = if open.is_some() && focused {
        ui.input_mut(|i| {
            (
                i.consume_key(none, egui::Key::ArrowDown),
                i.consume_key(none, egui::Key::ArrowUp),
                i.consume_key(none, egui::Key::Enter) || i.consume_key(none, egui::Key::Tab),
                i.consume_key(none, egui::Key::Escape),
            )
        })
    } else {
        (false, false, false, false)
    };
    let ask = focused
        && enabled
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::Space));
    let out = egui::TextEdit::singleline(text)
        .id(id)
        .desired_width(width)
        .interactive(enabled)
        .show(ui);
    let response = out.response.response;
    let cursor = out
        .cursor_range
        .map(|r| byte_offset(text, r.primary.index.0));
    if ask && let Some(c) = cursor {
        let completion = assist::complete(doc, this, &text[..c]);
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
        let list = egui::Area::new(key.with("list"))
            .fixed_pos(response.rect.left_bottom())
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
                    .is_some_and(|p| !list.response.rect.contains(p) && !response.rect.contains(p))
        });
        if pressed_away && insert.is_none() {
            open = None;
        }
    }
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
    }
    ui.data_mut(|d| match open {
        Some(o) => {
            d.insert_temp(key, o);
        }
        None => d.remove::<Open>(key),
    });
    response
}

/// The byte offset of character index `chars` in `s`.
fn byte_offset(s: &str, chars: usize) -> usize {
    s.char_indices().nth(chars).map_or(s.len(), |(k, _)| k)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn character_positions_become_byte_offsets() {
        assert_eq!(byte_offset("=§A.", 2), 3);
        assert_eq!(byte_offset("=mc.", 9), 4);
    }

    #[test]
    fn ctrl_space_lists_and_enter_inserts() {
        // ECC-035: Ctrl+Space opens the list for the word at the cursor, the arrow keys
        // choose, Enter inserts in the word's place.
        let doc = Document::new();
        let mut h = egui_kittest::Harness::<String>::builder()
            .with_size(egui::vec2(400.0, 400.0))
            .build_ui_state(
                |ui: &mut egui::Ui, text: &mut String| {
                    let l = ui.label("Formula");
                    formula_field(ui, "f", text, 200.0, true, &doc, None).labelled_by(l.id);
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
