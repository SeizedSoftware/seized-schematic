//! The formula field and the formula editor of the project generator (spec BLD-020): a field
//! shows a value or a formula on one line; its editor has several lines, comments, and a list
//! of the variables and selection values that fit where the cursor is.

use eframe::egui;
use seized_core::bld_formula as f;
use seized_core::bld_vars::{self, Variable};

use crate::i18n::I18n;

/// The variables a formula may read, and the language their display names are shown in.
#[derive(Clone, Copy)]
pub struct Readable<'a> {
    pub vars: &'a [Variable],
    /// Whether the built-in variables can be read too: they have no value in the
    /// questionnaire (BLD-021).
    pub built_in: bool,
    pub lang: &'a str,
}

impl Readable<'_> {
    fn all(&self) -> Vec<Variable> {
        let built_in = self.built_in.then_some(f::BUILT_IN).into_iter().flatten();
        let mut all = self.vars.to_vec();
        all.extend(built_in.map(|n| Variable {
            name: n.to_string(),
            ..Variable::default()
        }));
        all
    }

    /// What is wrong with `text`, when it is a formula: it does not read to its end, or it
    /// reads a variable there is not.
    pub fn error(&self, text: &str) -> Option<String> {
        if !f::is_formula(text) {
            return None;
        }
        match f::parse(text) {
            Err(e) => Some(e),
            Ok(e) => f::references(&e)
                .into_iter()
                .find(|n| !self.all().iter().any(|v| &v.name == n))
                .map(|n| format!("There is no variable {n}")),
        }
    }
}

/// An open formula editor.
#[derive(Debug, Clone, Default)]
struct Editor {
    text: String,
    /// The entry of the list that Enter takes; the list is closed when none.
    list: Option<usize>,
}

/// A label `name` and a field for the value or formula `text`, with the button of its editor:
/// two cells of a grid. True once `text` holds a new value.
pub fn row(ui: &mut egui::Ui, i: &I18n, name: &str, text: &mut String, read: Readable<'_>) -> bool {
    let label = ui.label(name);
    ui.vertical(|ui| field(ui, i, &label, name, text, read))
        .inner
}

/// The field of [`row`], for the label `label` that says `name`.
pub fn field(
    ui: &mut egui::Ui,
    i: &I18n,
    label: &egui::Response,
    name: &str,
    text: &mut String,
    read: Readable<'_>,
) -> bool {
    let id = label.id.with("formula");
    let mut changed = false;
    ui.horizontal(|ui| {
        // What the line cannot show is edited in the editor only.
        let line = f::single_line(text);
        if f::is_formula(text) && line != text.trim() {
            ui.add(egui::Label::new(line).truncate())
                .on_hover_text(text.as_str());
        } else {
            changed = crate::widgets::kept_line(ui, id, label, text);
        }
        let button = ui.small_button("…");
        let names = format!("{name}: {}", i.tr("Formula editor"));
        if crate::widgets::name_control(button, &names).clicked() {
            let editor = Editor {
                text: text.clone(),
                list: None,
            };
            ui.data_mut(|d| d.insert_temp(id, editor));
        }
    });
    if let Some(e) = read.error(text) {
        ui.colored_label(ui.visuals().error_fg_color, i.tr(&e));
    }
    if let Some(new) = window(ui.ctx(), i, id, name, read) {
        changed |= new != *text;
        *text = new;
    }
    changed
}

/// The editor of field `id`, while it is open; the text once it is confirmed.
fn window(
    ctx: &egui::Context,
    i: &I18n,
    id: egui::Id,
    name: &str,
    read: Readable<'_>,
) -> Option<String> {
    let mut e = ctx.data(|d| d.get_temp::<Editor>(id))?;
    let window = id.with("window");
    crate::help::name_dialog(ctx, window, "generator_formula");
    let mut answer = None;
    egui::Window::new(format!("{}: {name}", i.tr("Formula editor")))
        .id(window)
        .collapsible(false)
        .order(egui::Order::Foreground)
        .default_pos(ctx.content_rect().center())
        .pivot(egui::Align2::CENTER_CENTER)
        .show(ctx, |ui| {
            editor(ui, i, id, &mut e, read);
            answer = crate::app::ok_cancel(ui, i, "OK");
        });
    match answer {
        None => {
            ctx.data_mut(|d| d.insert_temp(id, e));
        }
        Some(ok) => {
            ctx.data_mut(|d| d.remove::<Editor>(id));
            return ok.then_some(e.text);
        }
    }
    None
}

fn editor(ui: &mut egui::Ui, i: &I18n, id: egui::Id, e: &mut Editor, read: Readable<'_>) {
    let field_id = id.with("text");
    let all = read.all();
    let cursor = |ctx: &egui::Context, text: &str| {
        egui::TextEdit::load_state(ctx, field_id)
            .and_then(|s| s.cursor.char_range())
            .map_or(text.chars().count(), |r| r.primary.index.into())
    };
    let before = |text: &str, at: usize| text.chars().take(at).collect::<String>();
    // The list's keys are taken before the field sees them.
    let mut take = false;
    if let Some(k) = &mut e.list {
        let offers =
            bld_vars::suggest(&before(&e.text, cursor(ui.ctx(), &e.text)), &all, read.lang);
        if !offers.is_empty() {
            ui.input_mut(|x| {
                let mut key = |key| x.consume_key(egui::Modifiers::NONE, key);
                if key(egui::Key::ArrowDown) {
                    *k += 1;
                }
                if key(egui::Key::ArrowUp) {
                    *k = k.saturating_sub(1);
                }
                take = key(egui::Key::Enter) || key(egui::Key::Tab);
            });
            *k = (*k).min(offers.len() - 1);
            if ui.input_mut(|x| x.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                e.list = None;
            }
        }
    }
    if ui.input_mut(|x| x.consume_key(egui::Modifiers::CTRL, egui::Key::Space)) {
        e.list = Some(0);
    }
    let l = ui.label(i.tr("Formula"));
    let r = ui
        .add(
            crate::widgets::multiline(&mut e.text)
                .id(field_id)
                .code_editor()
                .return_key(egui::KeyboardShortcut::new(
                    egui::Modifiers::COMMAND,
                    egui::Key::Enter,
                ))
                .desired_rows(6)
                .desired_width(480.0),
        )
        .labelled_by(l.id);
    if !r.has_focus() && !ui.memory(|m| m.focused().is_some()) {
        r.request_focus();
    }
    let at = cursor(ui.ctx(), &e.text);
    let left = before(&e.text, at);
    if r.changed() && left.trim_end().ends_with('=') {
        e.list = Some(0);
    }
    ui.weak(
        i.tr("Ctrl+Space lists the variables; Ctrl+Enter breaks the line; // starts a comment."),
    );
    if let Some(k) = e.list {
        let offers = bld_vars::suggest(&left, &all, read.lang);
        let mut taken = take.then(|| offers.get(k)).flatten();
        if offers.is_empty() && r.changed() {
            e.list = None;
        } else if offers.is_empty() {
            ui.weak(i.tr("No variable fits here"));
        }
        egui::ScrollArea::vertical()
            .id_salt("generator_formula_list")
            .max_height(140.0)
            .show(ui, |ui| {
                for (n, o) in offers.iter().enumerate() {
                    let r = ui.selectable_label(n == k, o);
                    if r.clicked() {
                        taken = Some(o);
                    }
                    if n == k && take {
                        r.scroll_to_me(None);
                    }
                }
            });
        if let Some(o) = taken {
            let end = insert(&mut e.text, at, o);
            let mut state = egui::TextEdit::load_state(ui.ctx(), field_id).unwrap_or_default();
            let c = egui::text::CCursor::new(end);
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::one(c)));
            egui::TextEdit::store_state(ui.ctx(), field_id, state);
            r.request_focus();
            e.list = None;
        }
    }
    match read.error(&e.text) {
        Some(error) => ui.colored_label(ui.visuals().error_fg_color, i.tr(&error)),
        None => ui.label(""),
    };
}

/// Puts offer `o` of [`bld_vars::suggest`] into `text` at character `at`, a variable in place
/// of the part of its name typed there; where the cursor goes.
fn insert(text: &mut String, at: usize, o: &str) -> usize {
    let chars: Vec<char> = text.chars().collect();
    let at = at.min(chars.len());
    let (from, new) = if o.starts_with('\'') {
        (at, format!(" {o}"))
    } else {
        let word = chars[..at]
            .iter()
            .rev()
            .take_while(|c| c.is_alphanumeric() || **c == '_')
            .count();
        let name = o.split_once(':').map_or(o, |(n, _)| n);
        (at - word, name.to_string())
    };
    // One blank between an operator and the value.
    let new = if from > 0 && chars[from - 1] == ' ' {
        new.trim_start().to_string()
    } else {
        new
    };
    let end = from + new.chars().count();
    *text = chars[..from]
        .iter()
        .copied()
        .chain(new.chars())
        .chain(chars[at..].iter().copied())
        .collect();
    end
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_offer_replaces_the_word_typed() {
        let mut t = "=Mo + 1".to_string();
        assert_eq!(insert(&mut t, 3, "Motor: The motor"), 6);
        assert_eq!(t, "=Motor + 1");
        let mut t = "=Mode==".to_string();
        assert_eq!(insert(&mut t, 7, "'On'"), 12);
        assert_eq!(t, "=Mode== 'On'");
        let mut t = "=Mode == ".to_string();
        insert(&mut t, 9, "'On'");
        assert_eq!(t, "=Mode == 'On'");
    }

    #[test]
    fn a_formula_reading_what_there_is_not_is_told() {
        let vars = [Variable {
            name: "Motor".into(),
            ..Variable::default()
        }];
        let read = |built_in| Readable {
            vars: &vars,
            built_in,
            lang: "en",
        };
        assert_eq!(read(true).error("=Motor + InstanceIndex"), None);
        assert!(read(false).error("=InstanceIndex").is_some());
        assert!(read(true).error("=Motor +").is_some());
        assert_eq!(read(true).error("Motor +"), None, "a plain value");
    }
}
