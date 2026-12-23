//! The code editor of the method editor (T11.50; spec ECT-002): row numbers, Rhai
//! highlighting, search and replace, indenting and outdenting the selected rows, and an undo
//! history of its own that covers those changes as well as typing.

use std::sync::Arc;

use eframe::egui::{self, text::CCursor, text_selection::CCursorRange};

use crate::i18n::I18n;

/// How far a row is indented.
const INDENT: &str = "    ";

/// The steps the history keeps.
const HISTORY: usize = 500;

/// What the editor keeps between frames.
#[derive(Debug, Clone, Default)]
struct State {
    undo: Vec<String>,
    redo: Vec<String>,
    /// The text as the editor last left it, to tell typing from outside changes.
    last: Option<String>,
    find: String,
    replace: String,
    /// The selection the text had when it last had the focus: the buttons take the focus.
    selection: Option<(usize, usize)>,
}

/// The id of the text field of editor `id`.
pub fn field_id(id: egui::Id) -> egui::Id {
    id.with("text")
}

/// The rows of `text` a selection from char `a` to char `b` covers: char ranges of their
/// starts and the end of the last.
fn rows(text: &str, a: usize, b: usize) -> (usize, usize) {
    let chars: Vec<char> = text.chars().collect();
    let (lo, mut hi) = (a.min(b), a.max(b));
    // A selection ending at the start of a row does not take that row.
    if hi > lo && hi > 0 && chars.get(hi - 1) == Some(&'\n') {
        hi -= 1;
    }
    let start = chars[..lo.min(chars.len())]
        .iter()
        .rposition(|c| *c == '\n')
        .map_or(0, |p| p + 1);
    let end = chars[hi.min(chars.len())..]
        .iter()
        .position(|c| *c == '\n')
        .map_or(chars.len(), |p| hi + p);
    (start, end)
}

/// `text` with the rows a selection from char `a` to char `b` covers indented (or outdented
/// by up to one step), and the new selection over those rows.
pub fn shift(text: &str, a: usize, b: usize, outdent: bool) -> (String, usize, usize) {
    let (start, end) = rows(text, a, b);
    let chars: Vec<char> = text.chars().collect();
    let block: String = chars[start..end].iter().collect();
    let shifted: Vec<String> = block
        .split('\n')
        .map(|row| {
            if outdent {
                let n = row
                    .chars()
                    .take(INDENT.len())
                    .take_while(|c| *c == ' ')
                    .count();
                if n == 0 && row.starts_with('\t') {
                    row[1..].to_string()
                } else {
                    row[n..].to_string()
                }
            } else {
                format!("{INDENT}{row}")
            }
        })
        .collect();
    let block = shifted.join("\n");
    let mut out: String = chars[..start].iter().collect();
    out.push_str(&block);
    out.extend(&chars[end..]);
    (out, start, start + block.chars().count())
}

/// Highlights Rhai source `text` (ECT-002): keywords, strings, numbers and comments.
fn highlight(ui: &egui::Ui, text: &str) -> egui::text::LayoutJob {
    const KEYWORDS: &[&str] = &[
        "let",
        "const",
        "fn",
        "private",
        "if",
        "else",
        "switch",
        "while",
        "loop",
        "do",
        "for",
        "in",
        "break",
        "continue",
        "return",
        "throw",
        "try",
        "catch",
        "import",
        "export",
        "as",
        "true",
        "false",
        "this",
        "self",
        "is_shared",
        "global",
    ];
    let font = egui::TextStyle::Monospace.resolve(ui.style());
    let v = ui.visuals();
    let (plain, keyword, string, number, comment) = (
        v.text_color(),
        if v.dark_mode {
            egui::Color32::from_rgb(120, 170, 255)
        } else {
            egui::Color32::from_rgb(0, 60, 200)
        },
        if v.dark_mode {
            egui::Color32::from_rgb(220, 170, 110)
        } else {
            egui::Color32::from_rgb(160, 70, 0)
        },
        if v.dark_mode {
            egui::Color32::from_rgb(170, 220, 140)
        } else {
            egui::Color32::from_rgb(20, 120, 40)
        },
        v.weak_text_color(),
    );
    let mut job = egui::text::LayoutJob::default();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    let push = |job: &mut egui::text::LayoutJob, from: usize, to: usize, color| {
        let s: String = chars[from..to].iter().collect();
        job.append(&s, 0.0, egui::TextFormat::simple(font.clone(), color));
    };
    while i < chars.len() {
        let c = chars[i];
        let start = i;
        let color = if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            comment
        } else if c == '/' && chars.get(i + 1) == Some(&'*') {
            i += 2;
            while i < chars.len() && !(chars[i] == '*' && chars.get(i + 1) == Some(&'/')) {
                i += 1;
            }
            i = (i + 2).min(chars.len());
            comment
        } else if c == '"' || c == '`' || c == '\'' {
            i += 1;
            while i < chars.len() && chars[i] != c {
                if chars[i] == '\\' {
                    i += 1;
                }
                i += 1;
            }
            i = (i + 1).min(chars.len());
            string
        } else if c.is_ascii_digit() {
            while i < chars.len()
                && (chars[i].is_ascii_alphanumeric() || chars[i] == '.' || chars[i] == '_')
            {
                i += 1;
            }
            number
        } else if c.is_alphabetic() || c == '_' {
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            if KEYWORDS.contains(&word.as_str()) {
                keyword
            } else {
                plain
            }
        } else {
            i += 1;
            plain
        };
        push(&mut job, start, i, color);
    }
    job
}

/// A code editor over `text` (ECT-002), named `label` for assistive technology; true when
/// the text changed.
pub fn show(ui: &mut egui::Ui, i: &I18n, id: egui::Id, text: &mut String, label: &str) -> bool {
    let mut st: State = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let field = field_id(id);
    let before = text.clone();
    // A change from outside (another method chosen, a save) starts a new history.
    if st.last.as_deref() != Some(text.as_str()) {
        st = State {
            find: st.find,
            replace: st.replace,
            selection: st.selection,
            ..State::default()
        };
    }
    let selection = |ui: &egui::Ui| {
        egui::text_edit::TextEditState::load(ui.ctx(), field)
            .and_then(|s| s.cursor.char_range())
            .map(|r| (r.primary.index.0, r.secondary.index.0))
    };
    let select = |ui: &egui::Ui, a: usize, b: usize| {
        let mut s = egui::text_edit::TextEditState::load(ui.ctx(), field).unwrap_or_default();
        s.cursor
            .set_char_range(Some(CCursorRange::two(CCursor::new(a), CCursor::new(b))));
        s.store(ui.ctx(), field);
    };
    #[derive(Clone, Copy, PartialEq)]
    enum Do {
        Undo,
        Redo,
        Indent,
        Outdent,
        Tab,
    }
    let mut todo = None;
    ui.horizontal(|ui| {
        if ui
            .add_enabled(!st.undo.is_empty(), egui::Button::new(i.tr("Undo")))
            .clicked()
        {
            todo = Some(Do::Undo);
        }
        if ui
            .add_enabled(!st.redo.is_empty(), egui::Button::new(i.tr("Redo")))
            .clicked()
        {
            todo = Some(Do::Redo);
        }
        if ui.button(i.tr("Indent")).clicked() {
            todo = Some(Do::Indent);
        }
        if ui.button(i.tr("Outdent")).clicked() {
            todo = Some(Do::Outdent);
        }
        ui.separator();
        let fl = ui.label(i.tr("Find"));
        ui.add(egui::TextEdit::singleline(&mut st.find).desired_width(100.0))
            .labelled_by(fl.id);
        let rl = ui.label(i.tr("Replace with"));
        ui.add(egui::TextEdit::singleline(&mut st.replace).desired_width(100.0))
            .labelled_by(rl.id);
        if ui
            .add_enabled(!st.find.is_empty(), egui::Button::new(i.tr("Find next")))
            .clicked()
        {
            let from = st
                .selection
                .or_else(|| selection(ui))
                .map_or(0, |(a, b)| a.max(b));
            let chars: Vec<char> = text.chars().collect();
            let needle: Vec<char> = st.find.chars().collect();
            let at = (from..chars.len())
                .chain(0..from)
                .find(|&k| chars[k..].starts_with(&needle));
            if let Some(k) = at {
                select(ui, k, k + needle.len());
                ui.memory_mut(|m| m.request_focus(field));
            }
        }
        if ui
            .add_enabled(!st.find.is_empty(), egui::Button::new(i.tr("Replace all")))
            .clicked()
            && text.contains(&st.find)
        {
            *text = text.replace(&st.find, &st.replace);
        }
    });
    // ECT-002: the keyboard while the text has the focus.
    if ui.memory(|m| m.has_focus(field)) {
        ui.input_mut(|inp| {
            let ctrl = egui::Modifiers::COMMAND;
            if inp.consume_key(ctrl | egui::Modifiers::SHIFT, egui::Key::Z)
                || inp.consume_key(ctrl, egui::Key::Y)
            {
                todo = Some(Do::Redo);
            } else if inp.consume_key(ctrl, egui::Key::Z) {
                todo = Some(Do::Undo);
            } else if inp.consume_key(egui::Modifiers::SHIFT, egui::Key::Tab) {
                todo = Some(Do::Outdent);
            } else if inp.consume_key(egui::Modifiers::NONE, egui::Key::Tab) {
                todo = Some(Do::Tab);
            }
        });
    }
    match todo {
        Some(Do::Undo) => {
            if let Some(prev) = st.undo.pop() {
                st.redo.push(std::mem::replace(text, prev));
            }
        }
        Some(Do::Redo) => {
            if let Some(next) = st.redo.pop() {
                st.undo.push(std::mem::replace(text, next));
            }
        }
        Some(d @ (Do::Indent | Do::Outdent | Do::Tab)) => {
            let (a, b) = st.selection.or_else(|| selection(ui)).unwrap_or((0, 0));
            let multi = text
                .chars()
                .skip(a.min(b))
                .take(a.max(b) - a.min(b))
                .any(|c| c == '\n');
            if d == Do::Tab && !multi {
                // A tab without rows selected puts an indent step at the cursor.
                let at = a.min(b);
                let mut chars: Vec<char> = text.chars().collect();
                chars.splice(at..a.max(b), INDENT.chars());
                *text = chars.into_iter().collect();
                select(ui, at + INDENT.len(), at + INDENT.len());
            } else {
                let (t, s, e) = shift(text, a, b, d == Do::Outdent);
                *text = t;
                select(ui, s, e);
            }
            ui.memory_mut(|m| m.request_focus(field));
        }
        None => {}
    }
    let mut layouter =
        |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap: f32| -> Arc<egui::Galley> {
            let mut job = highlight(ui, buf.as_str());
            job.wrap.max_width = wrap;
            ui.fonts_mut(|f| f.layout_job(job))
        };
    egui::ScrollArea::vertical()
        .id_salt(id.with("scroll"))
        .max_height(360.0)
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                // Row numbers in the text's own font, so they keep to its rows.
                let rows = text.split('\n').count().max(1);
                let numbers = (1..=rows)
                    .map(|n| n.to_string())
                    .collect::<Vec<_>>()
                    .join("\n");
                ui.add(
                    egui::Label::new(egui::RichText::new(numbers).monospace().weak())
                        .selectable(false),
                );
                let r = ui.add(
                    crate::widgets::multiline(text)
                        .id(field)
                        .code_editor()
                        .desired_width(f32::INFINITY)
                        .desired_rows(16)
                        .layouter(&mut layouter),
                );
                let name = label.to_string();
                r.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::MultilineTextInput, true, &name)
                });
                if r.has_focus() {
                    st.selection = selection(ui);
                }
            });
        });
    let changed = *text != before;
    // Typing, replacing and shifting are steps of the history; undo and redo move in it.
    if changed && !matches!(todo, Some(Do::Undo | Do::Redo)) {
        st.undo.push(before);
        if st.undo.len() > HISTORY {
            st.undo.remove(0);
        }
        st.redo.clear();
    }
    st.last = Some(text.clone());
    ui.data_mut(|d| d.insert_temp(id, st));
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_shift_in_and_out() {
        let text = "a\n    b\n  c\nd";
        // From inside row 2 to inside row 3: both rows.
        let (t, s, e) = shift(text, 3, 10, true);
        assert_eq!(t, "a\nb\nc\nd");
        assert_eq!((s, e), (2, 5));
        let (t, ..) = shift("x\ny", 0, 3, false);
        assert_eq!(t, "    x\n    y");
        // A selection ending at the start of a row leaves that row.
        let (t, ..) = shift("x\ny\n", 0, 2, false);
        assert_eq!(t, "    x\ny\n");
        assert_eq!(shift("\tz", 0, 0, true).0, "z");
    }

    #[test]
    fn outdenting_three_rows_and_undoing() {
        // ECT-002 AC: three rows selected and outdented shift left; undo restores them.
        use egui_kittest::kittest::Queryable;
        let start = "fn f() {\n    let a = 1;\n    let b = 2;\n    a + b\n}".to_string();
        let i = I18n::new("en");
        let id = egui::Id::unique("code_editor_test");
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(800.0, 400.0))
            .build_ui_state(
                move |ui: &mut egui::Ui, text: &mut String| {
                    show(ui, &i, id, text, "Body");
                },
                start.clone(),
            );
        h.run();
        h.get_by_role_and_label(egui::Role::MultilineTextInput, "Body")
            .focus();
        h.run();
        // Rows 2 to 4 selected.
        let mut s = egui::text_edit::TextEditState::load(&h.ctx, field_id(id)).unwrap_or_default();
        s.cursor.set_char_range(Some(CCursorRange::two(
            CCursor::new(9),
            CCursor::new(start.chars().count() - 2),
        )));
        s.store(&h.ctx, field_id(id));
        h.run();
        h.get_by_label("Outdent").click();
        h.run();
        assert_eq!(h.state(), "fn f() {\nlet a = 1;\nlet b = 2;\na + b\n}");
        h.get_by_label("Undo").click();
        h.run();
        assert_eq!(h.state(), &start);
        h.get_by_label("Redo").click();
        h.run();
        assert_eq!(h.state(), "fn f() {\nlet a = 1;\nlet b = 2;\na + b\n}");
        // The keys do the same while the text has the focus: Tab indents the rows back,
        // Ctrl+Z undoes it.
        h.get_by_role_and_label(egui::Role::MultilineTextInput, "Body")
            .focus();
        h.run();
        let mut s = egui::text_edit::TextEditState::load(&h.ctx, field_id(id)).unwrap_or_default();
        let end = h.state().chars().count() - 2;
        s.cursor
            .set_char_range(Some(CCursorRange::two(CCursor::new(9), CCursor::new(end))));
        s.store(&h.ctx, field_id(id));
        h.run();
        h.key_press(egui::Key::Tab);
        h.run();
        assert_eq!(h.state(), &start);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        h.run();
        assert_eq!(h.state(), "fn f() {\nlet a = 1;\nlet b = 2;\na + b\n}");
    }
}
