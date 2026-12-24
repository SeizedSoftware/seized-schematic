//! Reusable widgets.

use eframe::egui;
use seized_core::scheme::{SameName, SchemeError, SchemeOrigin, SchemeSet};

use crate::i18n::I18n;

/// What the user asked the scheme toolbar to do (UI-041). The caller performs it, usually
/// after asking for a name (New, Copy) or a file (Export, Import).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SchemeCmd {
    Select(String),
    New,
    Save,
    Copy,
    Delete,
    Export,
    Import,
    /// The answers to a same-named scheme in the file (NEWS-009): replace it, or keep it and
    /// import the others.
    ImportOverwrite,
    ImportKeep,
}

/// The Add buttons drawn in one pass, by which Insert finds the one it presses.
#[derive(Debug, Clone, Default)]
struct AddButtons {
    pass: u64,
    drawn: Vec<AddButton>,
    before: Vec<AddButton>,
}

#[derive(Debug, Clone, Copy)]
struct AddButton {
    id: egui::Id,
    layer: egui::LayerId,
    /// The window or panel the button is seen in.
    area: egui::Rect,
    y: f32,
}

fn add_buttons() -> egui::Id {
    egui::Id::unique("add_buttons")
}

/// The Add button Insert presses with the mouse at its place: of those in the window or panel
/// under it the nearest up or down, because a list has its button below or above.
fn insert_target(ctx: &egui::Context) -> Option<egui::Id> {
    let at = ctx.pointer_hover_pos()?;
    let layer = ctx.layer_id_at(at)?;
    let pass = ctx.cumulative_pass_nr();
    let all: AddButtons = ctx.data(|d| d.get_temp(add_buttons()))?;
    // Within a pass the buttons still to come are known from the one before only.
    let last = if all.pass == pass {
        &all.before
    } else if all.pass + 1 == pass {
        &all.drawn
    } else {
        return None;
    };
    last.iter()
        .filter(|b| b.layer == layer && b.area.contains(at))
        .min_by(|a, b| (a.y - at.y).abs().total_cmp(&(b.y - at.y).abs()))
        .map(|b| b.id)
}

/// Whether Insert adds to the list under the mouse, so that it is no shortcut there.
pub fn insert_adds(ctx: &egui::Context) -> bool {
    insert_target(ctx).is_some()
}

/// The button that adds an item to a list or table: pressed with the mouse, or with Insert
/// while the mouse is over the list (HPRJ-003, HLIB-004).
pub fn add_button(ui: &mut egui::Ui, label: &str, enabled: bool) -> bool {
    let r = ui.add_enabled(enabled, egui::Button::new(label));
    if !enabled {
        return false;
    }
    let ctx = ui.ctx();
    let inserts = !ctx.egui_wants_keyboard_input()
        && insert_target(ctx) == Some(r.id)
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Insert));
    let this = AddButton {
        id: r.id,
        layer: ui.layer_id(),
        area: ui.clip_rect(),
        y: r.rect.center().y,
    };
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| {
        let all: &mut AddButtons = d.get_temp_mut_or_default(add_buttons());
        if all.pass != pass {
            let drawn = std::mem::take(&mut all.drawn);
            all.before = if all.pass + 1 == pass {
                drawn
            } else {
                Vec::new()
            };
            all.pass = pass;
        }
        all.drawn.push(this);
    });
    r.clicked() || inserts
}

/// Scheme selector with the common toolbar: New, Save, Copy, Delete, Export, Import.
pub fn scheme_bar(
    ui: &mut egui::Ui,
    i: &I18n,
    id_salt: &str,
    set: &SchemeSet,
    selected: &str,
) -> Option<SchemeCmd> {
    let mut cmd = None;
    let editable = set.get(selected).is_some_and(|s| !s.origin.read_only());
    ui.horizontal(|ui| {
        let label = ui.label(i.tr("Scheme"));
        choice(ui, id_salt, set.label(selected), |ui| {
            for s in set.iter() {
                let text = match s.origin {
                    SchemeOrigin::Shipped => {
                        format!("{} ({})", set.label(&s.name), i.tr("shipped"))
                    }
                    SchemeOrigin::Project => format!("{} ({})", s.name, i.tr("project")),
                    // A cloud scheme's name carries its suffix already (MD-004).
                    SchemeOrigin::Cloud => s.name.clone(),
                    SchemeOrigin::User => s.name.clone(),
                };
                if ui.selectable_label(s.name == selected, text).clicked() {
                    cmd = Some(SchemeCmd::Select(s.name.clone()));
                }
            }
        })
        .labelled_by(label.id);
        let buttons = [
            ("New…", SchemeCmd::New, true, "Create a new scheme"),
            (
                "Save",
                SchemeCmd::Save,
                editable,
                "Save the current values in this scheme",
            ),
            (
                "Copy…",
                SchemeCmd::Copy,
                true,
                "Copy this scheme under a new name",
            ),
            ("Delete", SchemeCmd::Delete, editable, "Delete this scheme"),
            (
                "Export…",
                SchemeCmd::Export,
                true,
                "Export this scheme to a file",
            ),
            (
                "Import…",
                SchemeCmd::Import,
                true,
                "Import schemes from a file",
            ),
        ];
        for (text, c, enabled, tip) in buttons {
            let resp = ui
                .add_enabled(enabled, egui::Button::new(i.tr(text)))
                .on_hover_text(i.tr(tip));
            if resp.clicked() {
                cmd = Some(c);
            }
        }
    });
    if let Some(name) = &set.undecided
        && let Some(overwrite) = ask_overwrite(ui, i, name)
    {
        cmd = Some(if overwrite {
            SchemeCmd::ImportOverwrite
        } else {
            SchemeCmd::ImportKeep
        });
    }
    cmd
}

/// Asks whether an import may replace scheme `name` (NEWS-009); the answer once given.
pub(crate) fn ask_overwrite(ui: &mut egui::Ui, i: &I18n, name: &str) -> Option<bool> {
    let mut answer = None;
    ui.horizontal(|ui| {
        ui.colored_label(
            ui.visuals().warn_fg_color,
            format!(
                "{} {name}",
                i.tr("The file holds a scheme you already have:")
            ),
        );
        if ui.button(i.tr("Overwrite")).clicked() {
            answer = Some(true);
        }
        if ui.button(i.tr("Keep mine")).clicked() {
            answer = Some(false);
        }
    });
    answer
}

/// Characters offered by "Special characters" (UI-032): units, signs and arrows of
/// engineering texts, all in the bundled fonts.
const SPECIAL_CHARACTERS: &[&str] = &[
    "°", "±", "µ", "Ω", "²", "³", "×", "÷", "≤", "≥", "≠", "≈", "∞", "Δ", "Φ", "√", "€", "§",
];

/// A combo of the form names `forms` with "(none)" for an empty name (EDT-012).
pub fn form_combo(
    ui: &mut egui::Ui,
    i: &I18n,
    id: impl std::hash::Hash + std::fmt::Debug,
    forms: &[String],
    name: &mut String,
) -> egui::Response {
    let none = i.tr("(none)").to_string();
    let shown = if name.trim().is_empty() {
        none.clone()
    } else {
        name.clone()
    };
    egui::ComboBox::from_id_salt(id)
        .selected_text(shown)
        .show_ui(ui, |ui| {
            ui.selectable_value(name, String::new(), none);
            for f in forms {
                ui.selectable_value(name, f.clone(), f);
            }
        })
        .response
}

/// A drop-down of the plot frames `frames` (PRJ-007, ADR-0014, ADR-0076). An empty or
/// unknown name shows the frame pages get for it, the default, unless `unchanged` offers the
/// empty name under that label (several pages edited at once). Picking one marks the response
/// changed.
pub fn plot_frame_combo(
    ui: &mut egui::Ui,
    i: &I18n,
    id: impl std::hash::Hash + std::fmt::Debug,
    frames: &[String],
    name: &mut String,
    unchanged: Option<&str>,
) -> egui::Response {
    use seized_core::plot_frame;
    let keep = unchanged.filter(|_| name.trim().is_empty());
    let shown = if frames.iter().any(|f| f == name.trim()) {
        name.trim().to_string()
    } else {
        plot_frame::DEFAULT_FRAME.to_string()
    };
    let mut chosen: Option<String> = None;
    let mut r = egui::ComboBox::from_id_salt(id)
        .selected_text(keep.map_or_else(|| i.tr(&shown).to_string(), str::to_string))
        .show_ui(ui, |ui| {
            if let Some(label) = unchanged
                && ui.selectable_label(keep.is_some(), label).clicked()
            {
                chosen = Some(String::new());
            }
            for f in frames {
                if ui
                    .selectable_label(keep.is_none() && *f == shown, i.tr(f))
                    .clicked()
                {
                    chosen = Some(f.clone());
                }
            }
        })
        .response;
    if let Some(c) = chosen.filter(|c| c != name) {
        *name = c;
        r.mark_changed();
    }
    r
}

/// The behaviour of a menu holding fields: a click in one of them must not close it, as
/// egui's menus do by default. Its commands close it themselves (`ui.close()`).
const FORM_MENU: egui::PopupCloseBehavior = egui::PopupCloseBehavior::CloseOnClickOutside;

/// A context menu with number, text or choice fields among its commands. Its submenus stay
/// open for theirs too.
pub fn form_context_menu(resp: &egui::Response, add: impl FnOnce(&mut egui::Ui)) {
    egui::Popup::context_menu(resp)
        .close_behavior(FORM_MENU)
        .show(add);
}

/// A menu button whose menu has fields among its commands.
pub fn form_menu_button(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui)) {
    use egui::containers::menu::{MenuButton, MenuConfig};
    MenuButton::new(label)
        .config(MenuConfig::new().close_behavior(FORM_MENU))
        .ui(ui, add);
}

/// A choice from a list: a combo box, or in a menu a submenu. egui keeps one pop-up open, so
/// a combo box's list would close the menu it is in.
pub fn choice(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    selected: &str,
    add: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    if egui::containers::menu::is_in_menu(ui) {
        ui.menu_button(selected, add).response
    } else {
        egui::ComboBox::from_id_salt(id_salt)
            .selected_text(selected)
            .show_ui(ui, add)
            .response
    }
}

/// A combo box over the named choices `all`, for a value kept as its code.
pub fn code_choice<C: seized_core::format::Choice + PartialEq + Copy>(
    ui: &mut egui::Ui,
    i: &I18n,
    id: &str,
    all: &[C],
    code: &mut i64,
) -> egui::Response {
    let current = C::from_code(*code);
    egui::ComboBox::from_id_salt(id)
        .selected_text(i.tr(current.name()))
        .show_ui(ui, |ui| {
            for c in all {
                if ui.selectable_label(*c == current, i.tr(c.name())).clicked() {
                    *code = c.code();
                }
            }
        })
        .response
}

/// What was dropped on `r`, when it is a `T`. Asking egui for the payload takes it away
/// whatever its type, so that a drop target of several kinds would lose all but the first.
pub fn dropped<T: std::any::Any + Send + Sync>(r: &egui::Response) -> Option<std::sync::Arc<T>> {
    egui::DragAndDrop::has_payload_of_type::<T>(&r.ctx)
        .then(|| r.dnd_release_payload::<T>())
        .flatten()
}

/// Names a control that shows no text, such as a check box in a table: its tooltip and
/// accessible name.
pub fn name_control(r: egui::Response, name: &str) -> egui::Response {
    r.ctx.accesskit_node_builder(r.id, |n| n.set_label(name));
    r.on_hover_text(name)
}

/// The value-editing pop-up of a text field (UI-032): Cut, Copy, Paste, Delete, Special
/// characters, Line break and Multi-line input, acting on the field's selection. While the menu is open the
/// field has no focus: callers that store an edit when the field loses focus wait until no
/// pop-up is open ([`egui::Popup::is_any_open`]).
pub fn text_menu(resp: &egui::Response, text: &mut String, i: &I18n) {
    text_menu_with(resp, text, i, |_| {});
}

/// The part of `text` marked in the field `resp` (character positions, start and end); the
/// end of the text twice when the field has no cursor.
fn marked_range(state: &egui::text_edit::TextEditState, text: &str) -> (usize, usize) {
    let len = text.chars().count();
    state.cursor.char_range().map_or((len, len), |r| {
        let (x, y) = (r.primary.index.0.min(len), r.secondary.index.0.min(len));
        (x.min(y), x.max(y))
    })
}

/// The text marked in the field `resp` showing `text`; empty when nothing is.
pub fn marked_text(ctx: &egui::Context, resp: &egui::Response, text: &str) -> String {
    let (a, b) =
        egui::TextEdit::load_state(ctx, resp.id).map_or((0, 0), |state| marked_range(&state, text));
    text.chars().skip(a).take(b - a).collect()
}

/// [`text_menu`] with `extra` items after the standard ones (TRN-016: a multilingual field's
/// translation items).
pub fn text_menu_with(
    resp: &egui::Response,
    text: &mut String,
    i: &I18n,
    extra: impl FnOnce(&mut egui::Ui),
) {
    use egui::text::{CCursor, CCursorRange};
    resp.context_menu(|ui| {
        let ctx = ui.ctx().clone();
        let mut state = egui::TextEdit::load_state(&ctx, resp.id).unwrap_or_default();
        let (a, b) = marked_range(&state, text);
        let selected: String = text.chars().skip(a).take(b - a).collect();
        // Replaces the selection, puts the cursor after the insertion, focuses the field.
        let mut put = |text: &mut String, insert: &str| {
            *text = text
                .chars()
                .take(a)
                .chain(insert.chars())
                .chain(text.chars().skip(b))
                .collect();
            let at = CCursor::new(a + insert.chars().count());
            state.cursor.set_char_range(Some(CCursorRange::one(at)));
            state.clone().store(&ctx, resp.id);
            ctx.memory_mut(|m| m.request_focus(resp.id));
        };
        let any = a < b;
        if ui
            .add_enabled(any, egui::Button::new(i.tr("Cut")))
            .clicked()
        {
            ctx.copy_text(selected.clone());
            put(text, "");
            ui.close();
        }
        if ui
            .add_enabled(any, egui::Button::new(i.tr("Copy")))
            .clicked()
        {
            ctx.copy_text(selected.clone());
            ui.close();
        }
        if ui.button(i.tr("Paste")).clicked() {
            // The clipboard reaches a field only as a paste event: focus it and ask.
            put(text, "");
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            ui.close();
        }
        if ui
            .add_enabled(any, egui::Button::new(i.tr("Delete")))
            .clicked()
        {
            put(text, "");
            ui.close();
        }
        ui.separator();
        ui.menu_button(i.tr("Special characters"), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.set_max_width(160.0);
                for c in SPECIAL_CHARACTERS {
                    if ui.button(*c).clicked() {
                        put(text, c);
                        ui.close();
                    }
                }
            });
        });
        if ui.button(i.tr("Line break")).clicked() {
            put(text, "\n");
            ui.close();
        }
        if ui.button(i.tr("Multi-line input…")).clicked() {
            ctx.data_mut(|d| d.insert_temp(multi_line_id(resp.id), text.clone()));
            ui.close();
        }
        extra(ui);
    });
    multi_line_window(resp, text, i);
}

/// A one-line text field `width` wide, in a table cell too: a table gives a new cell the
/// least width there is, and a field that only wishes for more stays that narrow.
pub fn text_field(text: &mut dyn egui::TextBuffer, width: f32) -> egui::TextEdit<'_> {
    egui::TextEdit::singleline(text)
        .desired_width(width)
        .min_size(egui::vec2(width, 0.0))
}

/// A text field that hands its text over when it is left: `field` shows it, and what is
/// typed is kept under `key` meanwhile. A field on a plain copy of the stored text, made
/// anew for each frame, loses every key pressed. True once `text` holds a new value.
pub fn kept(
    ui: &mut egui::Ui,
    key: impl std::hash::Hash + std::fmt::Debug,
    text: &mut String,
    field: impl FnOnce(&mut egui::Ui, &mut String) -> egui::Response,
) -> bool {
    let id = ui.make_persistent_id(("kept_text", key));
    let mut typed: String = ui.data(|d| d.get_temp(id)).unwrap_or_else(|| text.clone());
    let r = field(ui, &mut typed);
    if r.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, typed));
        return false;
    }
    ui.data_mut(|d| d.remove::<String>(id));
    // Changed without the focus: a dialog of the field put its text in.
    if (r.lost_focus() || r.changed()) && typed != *text {
        *text = typed;
        return true;
    }
    false
}

/// [`kept`] with a plain one-line field named by `label`.
pub fn kept_line(
    ui: &mut egui::Ui,
    key: impl std::hash::Hash + std::fmt::Debug,
    label: &egui::Response,
    text: &mut String,
) -> bool {
    kept(ui, key, text, |ui, t| {
        ui.text_edit_singleline(t).labelled_by(label.id)
    })
}

/// A text field of several lines; every one in the application is made here. Enter
/// confirms the dialog a field is in (`ok_cancel`), so the line break is Ctrl+Enter in all
/// of them (GED-041): with the toolkit's default, Enter both broke the line and closed
/// the dialog, and a second line could not be typed at all.
pub fn multiline(text: &mut dyn egui::TextBuffer) -> egui::TextEdit<'_> {
    egui::TextEdit::multiline(text).return_key(egui::KeyboardShortcut::new(
        egui::Modifiers::COMMAND,
        egui::Key::Enter,
    ))
}

/// The editor of a source text in a view of its own: no dialog for Enter to confirm, so Enter
/// breaks the line.
pub fn code(text: &mut dyn egui::TextBuffer) -> egui::TextEdit<'_> {
    multiline(text)
        .code_editor()
        .return_key(egui::KeyboardShortcut::new(
            egui::Modifiers::NONE,
            egui::Key::Enter,
        ))
}

fn multi_line_id(field: egui::Id) -> egui::Id {
    field.with("multi_line_input")
}

/// The Multi-line input dialog of a text field (UI-032), while open: Enter takes the text
/// into the field, Ctrl+Enter breaks the line, Escape leaves the field as it was.
fn multi_line_window(resp: &egui::Response, text: &mut String, i: &I18n) {
    let ctx = resp.ctx.clone();
    let id = multi_line_id(resp.id);
    let Some(mut buf) = ctx.data(|d| d.get_temp::<String>(id)) else {
        return;
    };
    let mut done: Option<bool> = None;
    let window = id.with("window");
    crate::help::name_dialog(&ctx, window, "multi_line_input");
    egui::Window::new(i.tr("Multi-line input"))
        .id(window)
        .collapsible(false)
        .show(&ctx, |ui| {
            let l = ui.label(i.tr("Text"));
            let edit = ui.add(multiline(&mut buf).desired_rows(6).desired_width(360.0));
            let edit = edit.labelled_by(l.id);
            if !edit.has_focus() && !ui.ctx().memory(|m| m.focused().is_some()) {
                edit.request_focus();
            }
            if edit.has_focus() {
                // Consumed: the dialog holding the field must not take them too.
                let (enter, escape) = ui.input_mut(|inp| {
                    (
                        inp.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
                        inp.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
                    )
                });
                if enter {
                    done = Some(true);
                } else if escape {
                    done = Some(false);
                }
            }
            ui.weak(i.tr("Ctrl+Enter breaks the line"));
            if let Some(ok) = crate::app::ok_cancel(ui, i, "OK") {
                done = Some(ok);
            }
        });
    match done {
        None => {
            ctx.data_mut(|d| d.insert_temp(id, buf));
        }
        Some(ok) => {
            ctx.data_mut(|d| d.remove::<String>(id));
            if ok {
                *text = buf;
                // Back in the field, which stores the text as a typed one would be.
                ctx.memory_mut(|m| m.request_focus(resp.id));
            }
        }
    }
}

/// The scheme set a toolbar command works on.
pub struct SchemeTarget<'a> {
    pub set: &'a mut SchemeSet,
    /// The scheme selected in the toolbar.
    pub selected: &'a str,
    /// Where New, Copy and Import put schemes.
    pub origin: SchemeOrigin,
    /// Configuration folder; exports go to its `exports/`.
    pub config_root: &'a std::path::Path,
}

/// What [`run_scheme_cmd`] did, for the caller to follow up.
#[derive(Debug, Default, PartialEq)]
pub struct SchemeOutcome {
    /// The set changed: the caller saves it.
    pub changed: bool,
    /// The scheme now selected, when that changed (Select, New, Copy, Delete): the caller
    /// shows its values.
    pub selected: Option<String>,
    /// For the status bar (Export, Import).
    pub status: Option<String>,
}

/// Performs a toolbar command (UI-041). New stores `values()` (what the dialog shows) under
/// the name typed in `name`; Copy copies the selected scheme under that name; Save stores
/// `values()` in the selected scheme; Delete removes it and selects Default; Export writes
/// it to the exports folder; Import reads the file whose path is typed in `name`.
pub fn run_scheme_cmd(
    cmd: SchemeCmd,
    t: SchemeTarget<'_>,
    name: &mut String,
    values: impl FnOnce() -> std::collections::BTreeMap<String, seized_core::value::Value>,
    i: &I18n,
) -> Result<SchemeOutcome, String> {
    let mut out = SchemeOutcome::default();
    let typed = || -> Result<String, String> {
        let n = name.trim().to_string();
        if n.is_empty() {
            Err(i.tr("Enter a name first.").to_string())
        } else {
            Ok(n)
        }
    };
    match cmd {
        SchemeCmd::Select(n) => {
            if t.set.get(&n).is_none() {
                return Err(format!("no scheme named {n}"));
            }
            out.selected = Some(n);
        }
        SchemeCmd::New | SchemeCmd::Copy => {
            let n = typed()?;
            if cmd == SchemeCmd::New {
                t.set.create(&n, "", t.origin, values())
            } else {
                t.set.copy(t.selected, &n, "", t.origin)
            }
            .map_err(|e| e.to_string())?;
            name.clear();
            out.changed = true;
            out.selected = Some(n);
        }
        SchemeCmd::Save => {
            t.set
                .save(t.selected, values())
                .map_err(|e| e.to_string())?;
            out.changed = true;
        }
        SchemeCmd::Delete => {
            t.set.delete(t.selected).map_err(|e| e.to_string())?;
            out.changed = true;
            out.selected = Some(seized_core::scheme::DEFAULT_SCHEME.into());
        }
        SchemeCmd::Export => {
            let path = export_scheme(t.set, t.selected, t.config_root)?;
            out.status = Some(format!("{}: {}", i.tr("Exported"), path.display()));
        }
        SchemeCmd::Import | SchemeCmd::ImportOverwrite | SchemeCmd::ImportKeep => {
            let path = std::path::PathBuf::from(name.trim());
            let same = match cmd {
                SchemeCmd::ImportOverwrite => SameName::Overwrite,
                SchemeCmd::ImportKeep => SameName::Keep,
                _ => SameName::Refuse,
            };
            t.set.undecided = None;
            let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
            let names = match t.set.import(&text, t.origin, same) {
                // NEWS-009: the toolbar asks before the scheme is replaced.
                Err(SchemeError::Exists(n)) => {
                    t.set.undecided = Some(n);
                    return Ok(out);
                }
                r => r.map_err(|e| e.to_string())?,
            };
            out.changed = true;
            out.status = Some(format!("{} {}", i.tr("Imported"), names.join(", ")));
        }
    }
    Ok(out)
}

/// An ordered list of property keys, as list columns and property arrangements configure
/// them (UI-034, UI-035): each row with Up, Down and Remove, and a picker that appends one
/// of the candidates.
pub struct KeyList<'a> {
    pub id_salt: &'a str,
    /// `(key, name)` of every property the list may hold; also names the rows.
    pub candidates: &'a [(String, String)],
    /// Keys that cannot be removed (mandatory columns).
    pub fixed: &'a [&'a str],
    pub editable: bool,
}

impl KeyList<'_> {
    /// Shows `keys`; returns whether they changed.
    pub fn show(&self, ui: &mut egui::Ui, i: &I18n, keys: &mut Vec<String>) -> bool {
        let name = |k: &str| {
            self.candidates
                .iter()
                .find(|(key, _)| key == k)
                .map(|(_, n)| i.tr(n).to_string())
                .unwrap_or_else(|| k.to_string())
        };
        let mut action: Option<(usize, i32)> = None;
        for (n, k) in keys.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(name(k)).on_hover_text(k);
                if !self.editable {
                    return;
                }
                if ui
                    .add_enabled(n > 0, egui::Button::new("⏶").small())
                    .on_hover_text(i.tr("Move up"))
                    .clicked()
                {
                    action = Some((n, -1));
                }
                if ui
                    .add_enabled(n + 1 < keys.len(), egui::Button::new("⏷").small())
                    .on_hover_text(i.tr("Move down"))
                    .clicked()
                {
                    action = Some((n, 1));
                }
                let removable = !self.fixed.contains(&k.as_str());
                if ui
                    .add_enabled(removable, egui::Button::new(i.tr("Remove")).small())
                    .clicked()
                {
                    action = Some((n, 0));
                }
            });
        }
        let mut changed = false;
        if let Some((n, dir)) = action {
            match dir {
                0 => {
                    keys.remove(n);
                }
                -1 => keys.swap(n, n - 1),
                _ => keys.swap(n, n + 1),
            }
            changed = true;
        }
        if self.editable {
            let mut picked = None;
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Add property"));
                egui::ComboBox::from_id_salt(self.id_salt)
                    .selected_text("…")
                    .height(320.0)
                    .show_ui(ui, |ui| {
                        for (key, n) in self.candidates.iter().filter(|(k, _)| !keys.contains(k)) {
                            if ui
                                .selectable_label(false, i.tr(n))
                                .on_hover_text(key)
                                .clicked()
                            {
                                picked = Some(key.clone());
                            }
                        }
                    })
                    .response
                    .labelled_by(l.id);
            });
            if let Some(k) = picked {
                keys.push(k);
                changed = true;
            }
        }
        changed
    }
}

/// Exports one scheme to `<config>/exports/` (UI-041); returns the file written.
fn export_scheme(
    set: &SchemeSet,
    name: &str,
    config_root: &std::path::Path,
) -> Result<std::path::PathBuf, String> {
    let path = config_root.join("exports").join(set.export_file_name(name));
    let text = set.export(&[name]).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(path.parent().expect("has parent"))
        .and_then(|()| std::fs::write(&path, text))
        .map_err(|e| e.to_string())?;
    Ok(path)
}

/// The "insert path variable" menu beside a path field (PAGE-011, GED-046, UI-038): each
/// variable with its current value; the chosen one is added to the end of `text` as
/// `$(NAME)`.
pub fn path_variable_menu(
    ui: &mut egui::Ui,
    i: &I18n,
    vars: &seized_core::settings::PathVars,
    text: &mut String,
) {
    ui.menu_button("$(…)", |ui| {
        ui.label(egui::RichText::new(i.tr("Insert path variable")).strong());
        for (name, value) in vars.names() {
            if ui
                .button(format!("$({name})"))
                .on_hover_text(value)
                .clicked()
            {
                text.push_str(&format!("$({name})"));
                ui.close();
            }
        }
    })
    .response
    .on_hover_text(i.tr("Insert path variable"));
}

/// A collapsing row whose header holds icons (UI-020), which egui's collapsing header,
/// taking text only, cannot: `icons` draws them before `title`, which opens and closes the
/// row when clicked and is announced as a disclosure triangle, as on a collapsing header.
/// Returns the title's response and the header row's rectangle.
pub(crate) fn collapsing(
    ui: &mut egui::Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    default_open: bool,
    title: &str,
    icons: impl FnOnce(&mut egui::Ui),
    body: impl FnOnce(&mut egui::Ui),
) -> (egui::Response, egui::Rect) {
    use egui::collapsing_header::CollapsingState;
    let id = ui.make_persistent_id(salt);
    let state = CollapsingState::load_with_default_open(ui.ctx(), id, default_open);
    let (_, head, _) = state
        .show_header(ui, |ui| {
            icons(ui);
            ui.add(egui::Label::new(title).sense(egui::Sense::click()))
        })
        .body(|ui| body(ui));
    let row = head.response.rect;
    let label = head.inner;
    label.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::DisclosureTriangle, true, title)
    });
    if label.clicked() {
        let mut state = CollapsingState::load_with_default_open(ui.ctx(), id, default_open);
        state.toggle(ui);
        state.store(ui.ctx());
    }
    (label, row)
}

/// The value/unit level's rows of a grid (DEV-055, RPT-039): the display unit values are
/// converted to (none: unchanged), its decimal places, variable decimals and a zero shown
/// as empty.
pub fn value_unit_rows(
    ui: &mut egui::Ui,
    i: &I18n,
    id: &str,
    unit: &mut Option<String>,
    decimals: &mut u8,
    variable: &mut bool,
    zero_blank: &mut bool,
) {
    use seized_core::units::UnitGroup;
    let l = ui.label(i.tr("Display unit"));
    let none = i.tr("Unchanged").to_string();
    egui::ComboBox::from_id_salt(id)
        .selected_text(unit.clone().unwrap_or_else(|| none.clone()))
        .show_ui(ui, |ui| {
            ui.selectable_value(unit, None, none.clone());
            let mut seen = std::collections::HashSet::new();
            for g in UnitGroup::ALL {
                for u in g.units() {
                    if seen.insert(u.symbol) {
                        ui.selectable_value(
                            unit,
                            Some(u.symbol.to_string()),
                            format!("{} ({})", u.symbol, i.tr(g.display_name())),
                        );
                    }
                }
            }
        })
        .response
        .labelled_by(l.id);
    ui.end_row();
    let l = ui.label(i.tr("Decimal places"));
    ui.add_enabled(unit.is_some(), egui::DragValue::new(decimals).range(0..=10))
        .labelled_by(l.id);
    ui.end_row();
    ui.label("");
    ui.add_enabled(
        unit.is_some(),
        egui::Checkbox::new(variable, i.tr("Variable decimal places")),
    );
    ui.end_row();
    ui.label("");
    ui.checkbox(zero_blank, i.tr("Show 0 as empty"));
    ui.end_row();
}

/// The language rows of a placed text (DEV-054, GED-055): every display language (one
/// under the other or side by side), one language (variable), language-neutral, or one of
/// `languages`.
pub fn language_rows(
    ui: &mut egui::Ui,
    i: &I18n,
    id: &str,
    language: &mut String,
    horizontal: &mut bool,
    languages: &[String],
) {
    use seized_core::translation::{NEUTRAL, VARIABLE};
    let name = |l: &str| match l {
        "" => i.tr("All displayed languages").to_string(),
        VARIABLE => i.tr("One language (variable)").to_string(),
        NEUTRAL => i.tr("Language-neutral").to_string(),
        code => crate::dictionary_ui::language_label(i, code),
    };
    let l = ui.label(i.tr("Language"));
    egui::ComboBox::from_id_salt(id)
        .selected_text(name(language))
        .show_ui(ui, |ui| {
            for v in ["", VARIABLE, NEUTRAL]
                .into_iter()
                .chain(languages.iter().map(String::as_str))
            {
                ui.selectable_value(language, v.to_string(), name(v));
            }
        })
        .response
        .labelled_by(l.id);
    ui.end_row();
    ui.label("");
    ui.add_enabled(
        language.is_empty(),
        egui::Checkbox::new(horizontal, i.tr("Languages side by side")),
    );
    ui.end_row();
}

/// The grey text background of a write-protected project's row in trees and lists (UI-019):
/// `add` lays the row out horizontally, the background behind it when `protected`.
pub fn protected_row<R>(
    ui: &mut egui::Ui,
    protected: bool,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let bg = ui.painter().add(egui::Shape::Noop);
    let r = ui.horizontal(add);
    if protected {
        protected_background(ui, bg, r.response.rect);
    }
    r.inner
}

/// Fills placeholder shape `at` with the write-protected background over `rect` (UI-019).
pub fn protected_background(ui: &egui::Ui, at: egui::layers::ShapeIdx, rect: egui::Rect) {
    ui.painter().set(
        at,
        egui::Shape::rect_filled(rect, 0.0, ui.visuals().code_bg_color),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use seized_core::scheme::DEFAULT_SCHEME;
    use std::collections::BTreeMap;

    #[test]
    fn insert_presses_the_add_button_of_the_list_under_the_mouse() {
        // HPRJ-003, HLIB-004: Insert in tables and lists.
        let mut h = Harness::new_ui_state(
            |ui, (lists, keys): &mut ([usize; 3], usize)| {
                *keys += usize::from(
                    insert_adds(ui.ctx()) && ui.input(|i| i.key_pressed(egui::Key::Insert)),
                );
                let [first, second, off] = lists;
                ui.label("First");
                ui.add_space(60.0);
                *first += usize::from(add_button(ui, "Add", true));
                ui.add_space(40.0);
                *second += usize::from(add_button(ui, "Add too", true));
                ui.add_space(40.0);
                *off += usize::from(add_button(ui, "Add never", false));
            },
            ([0; 3], 0),
        );
        h.run();
        let press = |h: &mut Harness<'_, ([usize; 3], usize)>, over: &str| {
            let at = h.get_by_label(over).rect().center();
            h.hover_at(at);
            h.run();
            h.key_press(egui::Key::Insert);
            h.run();
        };
        press(&mut h, "First");
        assert_eq!(h.state(), &([1, 0, 0], 1));
        press(&mut h, "Add never");
        assert_eq!(h.state(), &([1, 1, 0], 2));
        // Beside the window the key is the program's.
        h.event(egui::Event::PointerGone);
        h.run();
        h.key_press(egui::Key::Insert);
        h.run();
        assert_eq!(h.state(), &([1, 1, 0], 2));
        h.get_by_label("Add").click();
        h.run();
        assert_eq!(h.state().0, [2, 1, 0]);
    }

    /// What is typed into a field on a stored text lasts until the field is left, and is
    /// handed over once. The field below it, on a plain copy, shows why.
    #[test]
    fn a_kept_field_holds_what_is_typed_until_it_is_left() {
        let mut h = Harness::new_ui_state(
            |ui, (stored, plain, times): &mut (String, String, usize)| {
                let l = ui.label("Kept");
                if kept_line(ui, "name", &l, stored) {
                    *times += 1;
                }
                let l = ui.label("Copy");
                let mut copy = plain.clone();
                let r = ui.text_edit_singleline(&mut copy).labelled_by(l.id);
                if r.lost_focus() && copy != *plain {
                    *plain = copy;
                }
            },
            ("Board".to_string(), "Board".to_string(), 0),
        );
        for n in 0..2 {
            h.get_all_by_role(egui::accesskit::Role::TextInput)
                .nth(n)
                .unwrap()
                .click();
            h.run();
            h.key_press(egui::Key::End);
            for c in [" ", "1", "2"] {
                h.event(egui::Event::Text(c.into()));
                h.run();
            }
            h.key_press(egui::Key::Enter);
            h.run();
            h.run();
        }
        let (stored, plain, times) = h.state();
        assert_eq!((stored.as_str(), *times), ("Board 12", 1));
        assert_eq!(plain, "Board", "a plain copy loses each key");
    }

    /// Every text field of several lines is made by `multiline`, which gives all of them
    /// the same line break (Ctrl+Enter); one made directly would break the line on Enter
    /// and close its dialog with the same key.
    #[test]
    fn multi_line_fields_are_made_in_one_place() {
        fn visit(dir: &std::path::Path, found: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    visit(&path, found);
                } else if path.extension().is_some_and(|e| e == "rs")
                    && path.file_name().is_some_and(|n| n != "widgets.rs")
                {
                    let text = std::fs::read_to_string(&path).unwrap();
                    for (n, line) in text.lines().enumerate() {
                        if line.contains("TextEdit::multiline(")
                            || line.contains("text_edit_multiline(")
                        {
                            found.push(format!("{}:{}", path.display(), n + 1));
                        }
                    }
                }
            }
        }
        let mut found = Vec::new();
        visit(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut found,
        );
        assert!(found.is_empty(), "use widgets::multiline: {found:?}");
    }

    struct State {
        set: SchemeSet,
        selected: String,
        last: Option<SchemeCmd>,
    }

    fn harness() -> Harness<'static, State> {
        let mut set = SchemeSet::new("g", BTreeMap::new());
        set.copy(DEFAULT_SCHEME, "Mine", "", SchemeOrigin::User)
            .unwrap();
        let state = State {
            set,
            selected: DEFAULT_SCHEME.into(),
            last: None,
        };
        Harness::new_ui_state(
            |ui, s: &mut State| {
                let i = I18n::new("en");
                if let Some(c) = scheme_bar(ui, &i, "test", &s.set, &s.selected) {
                    if let SchemeCmd::Select(n) = &c {
                        s.selected = n.clone();
                    }
                    s.last = Some(c);
                }
            },
            state,
        )
    }

    #[test]
    fn shipped_scheme_cannot_be_saved_or_deleted() {
        let mut h = harness();
        h.get_by_label("Delete").click();
        h.run();
        assert_eq!(h.state().last, None, "Delete is disabled for Default");
        h.get_by_label("Copy…").click();
        h.run();
        assert_eq!(h.state().last, Some(SchemeCmd::Copy));
    }

    #[test]
    fn selecting_a_user_scheme_enables_delete() {
        let mut h = harness();
        h.state_mut().selected = "Mine".into();
        h.run();
        h.get_by_label("Delete").click();
        h.run();
        assert_eq!(h.state().last, Some(SchemeCmd::Delete));
    }

    #[test]
    fn scheme_commands_new_copy_save_delete_export_import() {
        use seized_core::value::Value;
        let tmp = tempfile::tempdir().unwrap();
        let i = I18n::new("en");
        let v = |x: &str| BTreeMap::from([("k".to_string(), Value::Text(x.into()))]);
        let mut set = SchemeSet::new("g", v("default"));
        let mut name = String::new();
        let run = |set: &mut SchemeSet, cmd, selected: &str, name: &mut String, x: &str| {
            run_scheme_cmd(
                cmd,
                SchemeTarget {
                    set,
                    selected,
                    origin: SchemeOrigin::User,
                    config_root: tmp.path(),
                },
                name,
                || v(x),
                &i,
            )
        };
        assert!(
            run(&mut set, SchemeCmd::New, DEFAULT_SCHEME, &mut name, "a").is_err(),
            "a name is needed"
        );
        name = "A".into();
        let out = run(&mut set, SchemeCmd::New, DEFAULT_SCHEME, &mut name, "a").unwrap();
        assert_eq!((out.changed, out.selected.as_deref()), (true, Some("A")));
        assert!(name.is_empty(), "the name field is cleared");
        assert_eq!(
            set.get("A").unwrap().values,
            v("a"),
            "New takes the shown values"
        );
        name = "B".into();
        run(&mut set, SchemeCmd::Copy, "A", &mut name, "ignored").unwrap();
        assert_eq!(
            set.get("B").unwrap().values,
            v("a"),
            "Copy copies the scheme"
        );
        run(&mut set, SchemeCmd::Save, "B", &mut name, "b").unwrap();
        assert_eq!(set.get("B").unwrap().values, v("b"));
        assert!(run(&mut set, SchemeCmd::Save, DEFAULT_SCHEME, &mut name, "x").is_err());
        let out = run(&mut set, SchemeCmd::Export, "B", &mut name, "").unwrap();
        assert!(out.status.unwrap().contains("Exported"));
        let out = run(&mut set, SchemeCmd::Delete, "B", &mut name, "").unwrap();
        assert_eq!(out.selected.as_deref(), Some(DEFAULT_SCHEME));
        assert!(set.get("B").is_none());
        name = tmp
            .path()
            .join("exports")
            .join(set.export_file_name("B"))
            .display()
            .to_string();
        run(&mut set, SchemeCmd::Import, DEFAULT_SCHEME, &mut name, "").unwrap();
        assert_eq!(set.get("B").unwrap().values, v("b"), "imported back");
        // NEWS-009 AC: importing a same-named scheme asks first; declining keeps the old.
        run(&mut set, SchemeCmd::Save, "B", &mut name.clone(), "changed").unwrap();
        let out = run(&mut set, SchemeCmd::Import, DEFAULT_SCHEME, &mut name, "").unwrap();
        assert!(!out.changed);
        assert_eq!(set.undecided.as_deref(), Some("B"), "the toolbar asks");
        assert_eq!(set.get("B").unwrap().values, v("changed"), "kept");
        run(
            &mut set,
            SchemeCmd::ImportKeep,
            DEFAULT_SCHEME,
            &mut name,
            "",
        )
        .unwrap();
        assert_eq!(set.undecided, None);
        assert_eq!(set.get("B").unwrap().values, v("changed"), "declined");
        run(
            &mut set,
            SchemeCmd::ImportOverwrite,
            DEFAULT_SCHEME,
            &mut name,
            "",
        )
        .unwrap();
        assert_eq!(
            set.get("B").unwrap().values,
            v("b"),
            "overwritten on purpose"
        );
    }

    #[test]
    fn key_lists_keep_fixed_keys_and_add_candidates() {
        struct S {
            keys: Vec<String>,
            changed: bool,
        }
        let candidates = vec![
            ("full_name".to_string(), "Full name".to_string()),
            (
                "page_description".to_string(),
                "Page description".to_string(),
            ),
        ];
        let mut h = Harness::new_ui_state(
            move |ui, s: &mut S| {
                let list = KeyList {
                    id_salt: "cols",
                    candidates: &candidates,
                    fixed: &["full_name"],
                    editable: true,
                };
                s.changed |= list.show(ui, &I18n::new("en"), &mut s.keys);
            },
            S {
                keys: vec!["full_name".into()],
                changed: false,
            },
        );
        h.get_by_label("Remove").click();
        h.run();
        assert_eq!(h.state().keys, ["full_name"], "a mandatory column stays");
        h.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Add property")
            .click();
        h.run();
        h.get_by_label("Page description").click();
        h.run();
        assert_eq!(h.state().keys, ["full_name", "page_description"]);
        assert!(h.state().changed);
        h.get_all_by_label("⏶").last().unwrap().click(); // Move up
        h.run();
        assert_eq!(h.state().keys, ["page_description", "full_name"]);
    }
}
