//! Message management (T5.31, ADR-0070; spec RPT-007 to RPT-011): the project's check
//! messages in a table, filtered and narrowed to the selection, with the commands to go to
//! a message's object, flag messages completed and check again.

use std::collections::BTreeSet;

use eframe::egui;
use seized_core::check::{self, Category, Message, MessageFilter};
use seized_core::format::Choice;
use seized_core::object::ObjectId;
use seized_core::value::Value;

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};

/// The user setting holding the message filter (RPT-010: remembered across sessions).
pub const FILTER_SETTING: &str = "user.messages.filter";

/// The message list's state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MessagesPanel {
    pub selected: Option<ObjectId>,
    pub sort: crate::table::Sort,
    /// The filter applies (RPT-007: the "active" box).
    pub active: bool,
    /// Only the messages of what the navigators and the editor select (RPT-007).
    pub selection_only: bool,
    /// Delete display (RPT-008): the messages hidden until the next check run.
    pub hidden: BTreeSet<ObjectId>,
    /// The filter dialog, open, with the filter being edited.
    pub filter: Option<MessageFilter>,
    /// The help of this message number shows (RPT-001: F1).
    pub help: Option<u32>,
}

/// A category's icon (RPT-001): critical messages recognizable at a glance.
pub fn icon(c: Category) -> &'static str {
    match c {
        Category::Error => "⛔",
        Category::Warning => "⚠",
        Category::Note => "ℹ",
    }
}

impl AppState {
    /// The message filter as the user left it (RPT-010).
    pub fn message_filter(&self) -> MessageFilter {
        serde_json::from_str(&self.settings.text(FILTER_SETTING)).unwrap_or_default()
    }

    /// The objects the navigators and the editor select, for the Selection box (RPT-007):
    /// the selected pages, the editor's elements and the device navigator's functions.
    fn message_scope(&self) -> (Vec<ObjectId>, Vec<ObjectId>) {
        let pages = self.selection();
        let mut objects: Vec<ObjectId> = self.element_selection.ids.iter().copied().collect();
        objects.extend(self.device_nav.selected.iter().copied());
        (pages, objects)
    }

    /// The messages the list shows (RPT-007): not hidden by Delete display, passing the
    /// filter while it is active, and with Selection, those of the selection, unless the
    /// store holds more than the synchronization limit (RPT-011).
    pub fn message_rows(&self, p: &MessagesPanel) -> Vec<Message> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        let all = check::messages(&s.doc);
        let narrow = p.selection_only && all.len() <= check::SYNC_LIMIT;
        let filter = p.active.then(|| self.message_filter());
        let (pages, objects) = if narrow {
            self.message_scope()
        } else {
            Default::default()
        };
        all.into_iter()
            .filter(|m| !p.hidden.contains(&m.id))
            .filter(|m| filter.as_ref().is_none_or(|f| f.passes(m)))
            .filter(|m| {
                !narrow
                    || m.object.is_some_and(|o| objects.contains(&o))
                    || m.page.is_some_and(|pg| pages.contains(&pg))
            })
            .collect()
    }

    /// Flags messages `ids` completed or not (RPT-009), one step.
    pub fn set_messages_completed(&mut self, ids: &[ObjectId], on: bool) -> Result<(), String> {
        let label = self.i18n.tr("Completed").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit(&label, check::set_completed(ids, on))
            .map_err(|e| e.to_string())
    }

    /// Check only completed messages (RPT-009): the fixed ones go, the rest stay. Returns
    /// how many went.
    pub fn check_only_completed(&mut self) -> Result<usize, String> {
        let completion = self.completion();
        let changes = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let ctx = check::CheckContext {
                doc,
                completion: &completion,
                settings: &self.settings,
                pages: None,
                objects: None,
            };
            check::check_only_completed(&ctx)
        };
        let n = changes.len();
        if n > 0 {
            let label = self.i18n.tr("Check only completed messages").to_string();
            let p = self.project.as_mut().ok_or("no project is open")?;
            p.session
                .commit(&label, changes)
                .map_err(|e| e.to_string())?;
        }
        Ok(n)
    }

    /// Go to (graphic) for message `m` (RPT-008): its object selected on its page, the view
    /// on it; a message without an object opens its page.
    pub fn go_to_message(&mut self, m: &Message) -> Result<(), String> {
        self.preview_ids = m.object.into_iter().collect();
        match (m.object, m.page) {
            (Some(o), _) => self.go_to_object(o),
            (None, Some(page)) => {
                self.open_page(page);
                Ok(())
            }
            _ => Err("The message's object is gone".into()),
        }
    }
}

/// The text of message `m` in the dialog language (RPT-001).
fn text(i: &I18n, m: &Message) -> String {
    check::rule(m.number).map_or_else(String::new, |r| check::render(i.tr(r.text()), &m.args))
}

/// What the row's context menu asks.
enum Action {
    GoTo,
    CrossReferenced,
    AllRepresentations,
    Properties { global: bool },
    Synchronize,
    Help,
}

pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    ui.heading(i.tr("Messages"));
    if state.session().is_none() {
        ui.weak(i.tr("No project open."));
        return;
    }
    let mut p = std::mem::take(&mut state.messages_panel);
    let total = state
        .session()
        .map_or(0, |s| s.doc.of_class(check::MESSAGE_CLASS).count());
    let mut error: Option<String> = None;
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut p.active, i.tr("Filter active"));
        if ui.button(i.tr("Filter…")).clicked() {
            p.filter = Some(state.message_filter());
        }
        ui.add_enabled(
            total <= check::SYNC_LIMIT,
            egui::Checkbox::new(&mut p.selection_only, i.tr("Selection")),
        )
        .on_disabled_hover_text(
            i.tr("More than 1,000 messages: lower the project's message limit to narrow the list"),
        );
        if ui.button(i.tr("Delete display")).clicked() {
            if let Some(s) = state.session() {
                p.hidden = s.doc.of_class(check::MESSAGE_CLASS).map(|o| o.id).collect();
            }
            p.selected = None;
        }
        if ui.button(i.tr("Run check…")).clicked() {
            state.dialog = Some(Dialog::RunCheck(Box::new(state.run_check_dialog())));
        }
        if ui.button(i.tr("Check only completed messages")).clicked() {
            match state.check_only_completed() {
                Ok(n) => state.status = format!("{} {n}", i.tr("Messages resolved:")),
                Err(e) => error = Some(e),
            }
        }
    });
    let rows = state.message_rows(&p);
    // A check run replaces the messages: those hidden are gone then (RPT-008).
    if let Some(s) = state.session() {
        p.hidden.retain(|id| s.doc.get(*id).is_some());
    }
    let fmt = state.display_format();
    let page_name = |id: Option<ObjectId>| {
        id.and_then(|id| {
            state
                .session()?
                .doc
                .get(id)
                .map(|o| seized_core::page::PageRef(o).name().to_string())
        })
        .unwrap_or_default()
    };
    let titles: Vec<String> = [
        "",
        "Category",
        "Number",
        "Page",
        "Device tag",
        "Message",
        "Completed",
        "Generated by",
        "X",
        "Y",
        "Type of check",
    ]
    .iter()
    .map(|t| i.tr(t).to_string())
    .collect();
    let cells: Vec<Vec<String>> = rows
        .iter()
        .map(|m| {
            let (x, y) = m.at.map_or((String::new(), String::new()), |(x, y)| {
                (x.to_string(), y.to_string())
            });
            vec![
                icon(m.category).to_string(),
                i.tr(m.category.name()).to_string(),
                format!("{:06}", m.number),
                page_name(m.page),
                if m.object.is_none() && !m.dt.is_empty() {
                    format!("{} ({})", m.dt, i.tr("deleted"))
                } else {
                    m.dt.clone()
                },
                text(&i, m),
                Value::Bool(m.completed).display(&fmt),
                m.generator.clone(),
                x,
                y,
                i.tr(m.check_type.name()).to_string(),
            ]
        })
        .collect();
    let order = crate::nav_list::order(&cells, p.sort);
    let mut memory = state.table_memory("messages");
    let selected_row = p
        .selected
        .and_then(|s| order.iter().position(|r| rows[*r].id == s));
    let mut clicked: Option<usize> = None;
    let mut double: Option<usize> = None;
    let mut toggle: Option<usize> = None;
    let mut action: Option<(Action, usize)> = None;
    let out = crate::table::show(
        ui,
        &i,
        "messages",
        &titles,
        p.sort,
        &mut memory,
        order.len(),
        selected_row,
        crate::table::Features {
            configurable: false,
            keyboard: false,
            ..Default::default()
        },
        |ui, r, c| {
            let k = order[r];
            if c == 6 {
                let mut on = rows[k].completed;
                if ui.checkbox(&mut on, "").changed() {
                    toggle = Some(k);
                }
                return;
            }
            let resp = ui.selectable_label(Some(rows[k].id) == p.selected, &cells[k][c]);
            if resp.clicked() {
                clicked = Some(k);
            }
            if resp.double_clicked() {
                double = Some(k);
            }
            resp.context_menu(|ui| {
                let mut item = |ui: &mut egui::Ui, label: &str, a: Action| {
                    if ui.button(i.tr(label)).clicked() {
                        action = Some((a, k));
                        ui.close();
                    }
                };
                item(ui, "Go to (graphic)", Action::GoTo);
                item(ui, "Go to 2nd coordinate", Action::GoTo);
                item(ui, "Go to (cross-referenced)", Action::CrossReferenced);
                item(
                    ui,
                    "Go to (all representation types)",
                    Action::AllRepresentations,
                );
                item(ui, "Synchronize selection", Action::Synchronize);
                ui.separator();
                item(ui, "Properties", Action::Properties { global: false });
                item(
                    ui,
                    "Properties (global)",
                    Action::Properties { global: true },
                );
                ui.separator();
                item(ui, "Help", Action::Help);
            });
        },
    );
    if let Some(s) = out.sort_changed {
        p.sort = s;
    }
    if out.memory_changed {
        state.set_table_memory("messages", memory);
    }
    if let Some(k) = clicked.or(double) {
        p.selected = Some(rows[k].id);
        // UI-040: the preview shows the message's page with its object marked.
        state.preview_ids = rows[k].object.into_iter().collect();
        state.part_preview.clear();
    }
    if let Some(k) = double {
        action = Some((Action::GoTo, k));
    }
    if let Some(k) = toggle
        && let Err(e) = state.set_messages_completed(&[rows[k].id], !rows[k].completed)
    {
        error = Some(e);
    }
    // F1: the selected message's help (RPT-001).
    if ui.input(|inp| inp.key_pressed(egui::Key::F1))
        && let Some(m) = p.selected.and_then(|s| rows.iter().find(|m| m.id == s))
    {
        p.help = Some(m.number);
    }
    if let Some((a, k)) = action {
        let m = &rows[k];
        let r = match a {
            Action::GoTo => state.go_to_message(m),
            Action::CrossReferenced | Action::AllRepresentations => match m.object {
                Some(o) => state
                    .fill_go_to(
                        o,
                        if matches!(a, Action::CrossReferenced) {
                            seized_core::find::GoTo::CrossReferenced
                        } else {
                            seized_core::find::GoTo::AllRepresentations
                        },
                    )
                    .map(|_| ()),
                None => Err("The message's object is gone".into()),
            },
            Action::Properties { global } => match m.object {
                Some(o) => {
                    state.open_properties(o, global);
                    Ok(())
                }
                None => Err("The message's object is gone".into()),
            },
            Action::Synchronize => {
                if let Some(o) = m.object {
                    state.device_nav.selected = vec![o];
                    state.element_selection.ids = [o].into_iter().collect();
                }
                Ok(())
            }
            Action::Help => {
                p.help = Some(m.number);
                Ok(())
            }
        };
        if let Err(e) = r {
            error = Some(e);
        }
    }
    if let Some(n) = p.help {
        ui.separator();
        ui.horizontal(|ui| {
            ui.strong(format!("{:06}", n));
            if ui.small_button("✖").clicked() {
                p.help = None;
            }
        });
        if let Some(r) = check::rule(n) {
            ui.label(i.tr(r.help()));
        }
    }
    if let Some(f) = p.filter.as_mut() {
        let mut close = None;
        egui::Window::new(i.tr("Message filter"))
            .id(egui::Id::unique("message_filter"))
            .collapsible(false)
            .show(ui.ctx(), |ui| {
                close = filter_ui(ui, &i, f);
            });
        match close {
            Some(true) => {
                let f = p.filter.take().expect("open");
                let text = serde_json::to_string(&f).expect("filters serialize");
                if let Err(e) = state.set_setting(FILTER_SETTING, Value::Text(text)) {
                    error = Some(e);
                }
                p.active = true;
            }
            Some(false) => p.filter = None,
            None => {}
        }
    }
    if let Some(e) = error {
        state.status = e;
    }
    state.messages_panel = p;
}

/// The message filter dialog (RPT-010); `Some(true)` on OK.
fn filter_ui(ui: &mut egui::Ui, i: &I18n, f: &mut MessageFilter) -> Option<bool> {
    let mut classes: Vec<u32> = check::rules()
        .iter()
        .map(|r| check::class_of(r.number()).0)
        .collect();
    classes.dedup();
    classes.sort_unstable();
    classes.dedup();
    egui::ScrollArea::vertical()
        .id_salt("message_filter_classes")
        .max_height(220.0)
        .show(ui, |ui| {
            egui::Grid::new("message_filter_grid")
                .num_columns(3)
                .show(ui, |ui| {
                    for c in classes {
                        let mut on = !f.hidden_classes.contains(&c);
                        if ui.checkbox(&mut on, "").changed() {
                            if on {
                                f.hidden_classes.retain(|x| *x != c);
                            } else {
                                f.hidden_classes.push(c);
                            }
                        }
                        ui.label(format!("{c:03}"));
                        ui.label(i.tr(check::class_of(c * 1000 + 1).1));
                        ui.end_row();
                    }
                });
        });
    ui.separator();
    ui.horizontal_wrapped(|ui| {
        for t in check::Trade::ALL {
            let mut on = !f.hidden_trades.contains(&t);
            if ui.checkbox(&mut on, i.tr(t.label())).changed() {
                if on {
                    f.hidden_trades.retain(|x| *x != t);
                } else {
                    f.hidden_trades.push(t);
                }
            }
        }
    });
    ui.horizontal(|ui| {
        for (c, label) in [
            (Category::Error, "Errors"),
            (Category::Warning, "Warnings"),
            (Category::Note, "Notes"),
        ] {
            let mut on = !f.hidden_categories.contains(&c.code());
            if ui.checkbox(&mut on, i.tr(label)).changed() {
                if on {
                    f.hidden_categories.retain(|x| *x != c.code());
                } else {
                    f.hidden_categories.push(c.code());
                }
            }
        }
    });
    ui.checkbox(&mut f.show_completed, i.tr("Completed messages"));
    crate::app::ok_cancel(ui, i, "OK")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn the_list_filters_narrows_to_the_selection_and_hides_on_delete_display() {
        // RPT-007 acceptance: Selection with a page selected keeps only its messages;
        // RPT-008: Delete display empties the list; RPT-009: the completed flag.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let mut pages = Vec::new();
        for n in ["1", "2"] {
            let page = s
                .create_page(n, seized_core::PageType::SchematicMultiLine, "", "", "")
                .unwrap();
            s.place_symbol(
                page,
                seized_geom::Point::new(100.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
            pages.push(page);
        }
        let scheme = s.check_scheme();
        s.run_check(&scheme, true).unwrap();
        let mut p = MessagesPanel::default();
        let all = s.message_rows(&p);
        assert!(!all.is_empty());
        assert!(all.iter().any(|m| m.page == Some(pages[0])));
        assert!(all.iter().any(|m| m.page == Some(pages[1])));
        // Selection: the first page's.
        s.selected_page = Some(pages[0]);
        s.extra_selection.clear();
        p.selection_only = true;
        let narrowed = s.message_rows(&p);
        assert!(!narrowed.is_empty());
        assert!(narrowed.iter().all(|m| m.page == Some(pages[0])));
        p.selection_only = false;
        // Completed messages are hidden by the active filter.
        let first = all[0].id;
        s.set_messages_completed(&[first], true).unwrap();
        p.active = true;
        assert!(!s.message_rows(&p).iter().any(|m| m.id == first));
        p.active = false;
        // Delete display.
        p.hidden = s
            .session()
            .unwrap()
            .doc
            .of_class(check::MESSAGE_CLASS)
            .map(|o| o.id)
            .collect();
        assert!(s.message_rows(&p).is_empty());
        // The completed message's cause still stands: it stays.
        assert_eq!(s.check_only_completed().unwrap(), 0);
    }
}
