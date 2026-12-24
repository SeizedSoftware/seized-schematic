//! The harness library editor's window (spec HLIB-033, HLIB-034, HLIB-037, HPRT-001): the
//! library view with the category tree, the parts list, the part info sidebar and the query
//! panel, and one tab for each open part. The dialogs it opens are in
//! `harness_library_view_ui`; what a part's tab shows is in `harness_library_ui`.

use std::collections::BTreeSet;

use eframe::egui;
use seized_core::harness_category_tree as ct;
use seized_core::harness_library::{self as hl, Category, ItemType};
use seized_core::harness_library_exchange::Scope;
use seized_core::harness_library_ops as lo;
use seized_core::harness_part::NewItem;
use seized_core::object::ObjectId;
use seized_core::parts;

use crate::harness_library_ui::{Ask, Dialog, LibraryWindow, NewCategory};
use crate::harness_library_view_ui as view;
use crate::i18n::I18n;
use crate::state::AppState;
use crate::widgets::text_field;

/// The tabs of the library view; an open part's tab is [`LibraryWindow::part`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Library,
    AccessoryLists,
    Styles,
}

/// The library editor window with its dialogs.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    crate::harness_library_ui::dialog(state, ctx);
    let covered = state.library_part_open();
    let Some(mut w) = state.harness_window.take_if(|w| !(w.behind && covered)) else {
        return;
    };
    w.behind = false;
    w.locked = state.harness_locked_parts();
    w.waiting = state.harness_waiting_parts();
    if let Ok(doc) = state.library_doc() {
        w.open.retain(|id| doc.get(*id).is_some());
        w.selected.retain(|id| doc.get(*id).is_some());
        w.part = w.part.filter(|id| w.open.contains(id));
    }
    let i = state.i18n.clone();
    let title = match &state.harness_library {
        Some(l) if l.read_only => format!(
            "{} – {} ({})",
            i.tr("Harness library"),
            l.name,
            i.tr("read-only")
        ),
        Some(l) => format!("{} – {}", i.tr("Harness library"), l.name),
        None => i.tr("Harness library").to_string(),
    };
    let mut open = true;
    let mut ask: Option<Ask> = None;
    egui::Window::new(title)
        .id(egui::Id::unique("harness_library"))
        .open(&mut open)
        .default_size([1080.0, 640.0])
        .show(ctx, |ui| contents(state, ui, &i, &mut w, &mut ask));
    view::dialogs(state, ctx, &i, &mut w, &mut ask);
    crate::harness_chooser_ui::window(state, ctx, &i, &mut w.chooser, &mut ask);
    crate::library_sync_ui::master_dialog(state, ctx, &i, &mut w.master, &mut ask);
    // The window is back in its place before the request runs: requests open parts, show
    // results and close their own dialogs in it.
    state.harness_window = open.then_some(w);
    if let Some(f) = ask {
        if let Some(w) = &mut state.harness_window {
            w.message = None;
        }
        if let Err(e) = f(state) {
            match &mut state.harness_window {
                Some(w) => w.message = Some(e),
                None => state.report_error(e),
            }
        }
    }
}

fn contents(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    w: &mut LibraryWindow,
    ask: &mut Option<Ask>,
) {
    ui.horizontal_wrapped(|ui| menus(state, ui, i, w, ask));
    if let Some(m) = &w.message {
        ui.colored_label(ui.visuals().error_fg_color, i.tr(m));
    }
    if state.harness_library.is_none() {
        ui.separator();
        ui.label(i.tr("No library is open."));
        return;
    }
    tabs(state, ui, i, w, ask);
    ui.separator();
    if let Some(part) = w.part {
        egui::ScrollArea::both()
            .id_salt(("harness_part_view", part))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                crate::harness_library_ui::part_view(state, ui, i, w, part, ask);
            });
        return;
    }
    match w.page {
        Page::Library => library_page(state, ui, i, w, ask),
        Page::AccessoryLists => {
            egui::ScrollArea::vertical()
                .id_salt("harness_accessory_lists")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    crate::harness_part_extras_ui::lists(state, ui, i, w, ask);
                });
        }
        Page::Styles => {
            let Ok(doc) = state.library_doc() else { return };
            let mut asks = Vec::new();
            egui::ScrollArea::vertical()
                .id_salt("harness_styles")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    crate::style_ui::library_panel(ui, i, doc, &mut w.styles, &mut asks);
                });
            if let Some(a) = asks.pop() {
                *ask = Some(a);
            }
        }
    }
}

/// The menus above the tabs: libraries, import and export, tools, settings.
fn menus(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    w: &mut LibraryWindow,
    ask: &mut Option<Ask>,
) {
    ui.menu_button(i.tr("Library"), |ui| {
        if ui.button(i.tr("New library…")).clicked() {
            state.harness_dialog = Some(crate::harness_library_ui::new_dialog(state));
            ui.close();
        }
        if ui.button(i.tr("Connect to library…")).clicked() {
            state.harness_dialog = Some(Dialog::Connect {
                connection: String::new(),
                password: String::new(),
                remember: false,
                error: None,
            });
            ui.close();
        }
        ui.menu_button(i.tr("Recent libraries"), |ui| recent(state, ui, i, ask));
        ui.separator();
        let writable = state.harness_library.as_ref().is_some_and(|l| !l.read_only);
        if ui
            .add_enabled(writable, egui::Button::new(i.tr("Master data…")))
            .clicked()
        {
            w.master = Some(crate::library_sync_ui::MasterForm::of(state));
            ui.close();
        }
        if ui.button(i.tr("Synchronizer…")).clicked() {
            *ask = Some(Box::new(|s: &mut AppState| s.open_synchronizer()));
            ui.close();
        }
    });
    if let Some(l) = &state.harness_library {
        let connection = l.connection.display().to_string();
        let drafts = state.harness_drafts();
        if ui
            .add_enabled(
                !drafts.is_empty(),
                egui::Button::new(format!("{} ({})", i.tr("Save"), drafts.len())),
            )
            .clicked()
        {
            w.saving = Some(drafts);
            w.closing = None;
        }
        if ui.button(i.tr("New part…")).clicked() {
            state.harness_dialog =
                Some(new_part(&state.harness_categories(), w.category.as_deref()));
        }
        ui.menu_button(i.tr("Import"), |ui| {
            if ui.button(i.tr("Import library…")).clicked() {
                *ask = Some(Box::new(|s: &mut AppState| s.pick_library_import()));
                ui.close();
            }
            if ui.button(i.tr("Import external data…")).clicked() {
                state.harness_dialog = Some(Dialog::Import(Box::default()));
                ui.close();
            }
        });
        ui.menu_button(i.tr("Export"), |ui| {
            let mut offer = |ui: &mut egui::Ui, label: &str, scope: Option<Scope>| {
                if ui
                    .add_enabled(scope.is_some(), egui::Button::new(i.tr(label)))
                    .clicked()
                    && let Some(scope) = scope
                {
                    *ask = Some(export(scope));
                    ui.close();
                }
            };
            offer(ui, "Export library…", Some(Scope::Library));
            offer(
                ui,
                "Export category…",
                w.category
                    .clone()
                    .filter(|c| !c.is_empty())
                    .map(Scope::Category),
            );
            offer(
                ui,
                "Export parts…",
                (!w.selected.is_empty()).then(|| Scope::Parts(w.selected.clone())),
            );
        });
        ui.menu_button(i.tr("Tools"), |ui| {
            if ui.button(i.tr("Batch actions…")).clicked() {
                w.batch = Some(Default::default());
                ui.close();
            }
            if ui.button(i.tr("Compress / repair")).clicked() {
                *ask = Some(Box::new(|s: &mut AppState| s.compress_harness_library()));
                ui.close();
            }
            if ui.button(i.tr("Statistics")).clicked() {
                w.statistics = true;
                ui.close();
            }
            if ui.button(i.tr("AWG chart")).clicked() {
                w.awg_chart = true;
                ui.close();
            }
            // HLIB-022: the library's own user-defined properties.
            if ui.button(i.tr("User-defined properties…")).clicked() {
                *ask = Some(Box::new(|s: &mut AppState| {
                    s.open_user_properties(crate::property_panel::GridDoc::Library)
                }));
                ui.close();
            }
        });
        // HLIB-073: the plug-ins that target the library editor.
        crate::plugins::module_menu(state, ui, i, "library");
        ui.weak(connection);
    }
}

fn recent(state: &AppState, ui: &mut egui::Ui, i: &I18n, ask: &mut Option<Ask>) {
    for (path, pinned) in state.harness_recent().shown() {
        let label = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        ui.horizontal(|ui| {
            if ui
                .button(&label)
                .on_hover_text(path.display().to_string())
                .clicked()
            {
                let p = path.clone();
                *ask = Some(Box::new(move |s: &mut AppState| {
                    crate::harness_library_ui::connect(s, &p)
                }));
                ui.close();
            }
            let pin = if pinned { i.tr("Unpin") } else { i.tr("Pin") };
            if ui.small_button(pin).clicked() {
                let p = path.clone();
                *ask = Some(Box::new(move |s: &mut AppState| s.toggle_harness_pin(&p)));
            }
            // HLIB-007: Delete removes the entry without asking.
            if ui.small_button(i.tr("Delete")).clicked() {
                let p = path.clone();
                *ask = Some(Box::new(move |s: &mut AppState| {
                    s.remove_harness_recent(&p)
                }));
            }
        });
    }
}

/// Export (HLIB-010): the location is asked first; the extension is added.
pub(crate) fn export(scope: Scope) -> Ask {
    Box::new(move |s: &mut AppState| s.pick_library_export(&scope))
}

/// The create-part wizard, which in a category starts with its type (HPRT-002).
pub(crate) fn new_part(cats: &[Category], category: Option<&str>) -> Dialog {
    let within = category.and_then(|k| cats.iter().find(|c| c.key() == k));
    Dialog::CreatePart {
        group: None,
        item_type: within.map(|c| c.item_type),
        data: NewItem {
            category: within.map(Category::key).unwrap_or_default(),
            ..NewItem::default()
        },
        wire: Default::default(),
        error: None,
    }
}

/// The library view's pages and the open parts (HLIB-033: the part view shows while a part
/// is edited, the library view when its own tab is chosen).
fn tabs(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    w: &mut LibraryWindow,
    ask: &mut Option<Ask>,
) {
    let Ok(doc) = state.library_doc() else { return };
    ui.horizontal_wrapped(|ui| {
        for (page, label) in [
            (Page::Library, "Library view"),
            (Page::AccessoryLists, "Accessory lists"),
            (Page::Styles, "Style library"),
        ] {
            let on = w.part.is_none() && w.page == page;
            if ui.selectable_label(on, i.tr(label)).clicked() {
                w.page = page;
                w.show_part(None);
            }
        }
        for id in w.open.clone() {
            let Some(o) = doc.get(id) else { continue };
            let label = format!(
                "{}{}",
                parts::Part(o).label(),
                if lo::is_draft(o) { "*" } else { "" }
            );
            let r = ui.selectable_label(w.part == Some(id), label);
            if r.clicked() {
                w.show_part(Some(id));
            }
            let close = ui
                .small_button("×")
                .on_hover_text(i.tr("Close the part"))
                .clicked();
            if close || r.middle_clicked() {
                if lo::is_draft(o) {
                    // HLIB-033: closing an unsaved part asks.
                    w.saving = Some(vec![id]);
                    w.closing = Some(id);
                } else {
                    *ask = Some(Box::new(move |s: &mut AppState| s.close_harness_part(id)));
                }
            }
        }
    });
}

fn library_page(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    w: &mut LibraryWindow,
    ask: &mut Option<Ask>,
) {
    egui::Panel::left("harness_library_categories")
        .resizable(true)
        .default_size(230.0)
        .show(ui, |ui| {
            ui.strong(i.tr("Categories"));
            egui::ScrollArea::both()
                .id_salt("harness_categories")
                .auto_shrink([false, false])
                .show(ui, |ui| categories(state, ui, i, w, ask));
        });
    // Always there: were it to come with the first click on a part, the list would narrow
    // and move away under a double click.
    egui::Panel::right("harness_library_part_info")
        .resizable(true)
        .default_size(280.0)
        .show(ui, |ui| {
            if w.selected.is_empty() {
                ui.weak(i.tr("Select a part to see its data."));
                return;
            }
            egui::ScrollArea::vertical()
                .id_salt("harness_part_info")
                .auto_shrink([false, false])
                .show(ui, |ui| view::part_info(state, ui, i, w, ask));
        });
    egui::CentralPanel::default().show(ui, |ui| {
        crate::harness_query_ui::command_bar(state, ui, i, w);
        crate::harness_query_ui::panel(state, ui, i, w, ask);
        // A running query, quick search or Where used shows its results until Stop
        // (HLIB-036, HLIB-037).
        if let Some(results) = w.results.clone() {
            view::parts_list(state, ui, i, w, results, None, ask);
        } else if !w.place.is_empty() {
            let t = w.category.clone().and_then(|key| {
                state
                    .harness_categories()
                    .iter()
                    .find(|c| c.key() == key)
                    .map(|c| c.item_type)
            });
            let all = state
                .library_doc()
                .map(|doc| ct::parts_at(doc, &w.place))
                .unwrap_or_default();
            view::parts_list(state, ui, i, w, all, t, ask);
        } else {
            ui.weak(i.tr("Choose a category to list its parts."));
        }
    });
}

/// The rows of `nodes` no collapsed node hides.
fn shown<'n>(collapsed: &BTreeSet<String>, nodes: &'n [ct::Node]) -> Vec<&'n ct::Node> {
    let mut hidden_below = usize::MAX;
    nodes
        .iter()
        .filter(|n| {
            if n.depth > hidden_below {
                return false;
            }
            hidden_below = if collapsed.contains(&n.key()) {
                n.depth
            } else {
                usize::MAX
            };
            true
        })
        .collect()
}

/// The keys of the category tree (HLIB-033): `+` and `-` open and close the selected node,
/// `*` opens it with everything below, `/` closes all.
fn tree_keys(ui: &egui::Ui, w: &mut LibraryWindow, nodes: &[ct::Node]) {
    if ui.ctx().egui_wants_keyboard_input() || !ui.ui_contains_pointer() {
        return;
    }
    let typed: Vec<char> = ui.input(|k| {
        k.events
            .iter()
            .filter_map(|e| match e {
                egui::Event::Text(t) => t.chars().next(),
                _ => None,
            })
            .collect()
    });
    for c in typed {
        let selected = ct::key(&w.place);
        match c {
            '+' => {
                w.collapsed.remove(&selected);
            }
            '-' if !selected.is_empty() => {
                w.collapsed.insert(selected);
            }
            '*' => {
                w.collapsed.remove(&selected);
                let at = nodes.iter().position(|n| n.key() == selected);
                for n in at.map_or(&[][..], |at| &nodes[at + 1..]) {
                    if n.depth <= nodes[at.unwrap_or_default()].depth {
                        break;
                    }
                    w.collapsed.remove(&n.key());
                }
            }
            '/' => w.collapsed = nodes.iter().map(ct::Node::key).collect(),
            _ => {}
        }
    }
}

fn categories(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    w: &mut LibraryWindow,
    ask: &mut Option<Ask>,
) {
    let cats = state.harness_categories();
    let nodes = state
        .library_doc()
        .map(|doc| ct::nodes(doc, &cats, &ct::levels(&state.settings)))
        .unwrap_or_default();
    tree_keys(ui, w, &nodes);
    if ui.input(|k| k.key_pressed(egui::Key::F5)) {
        *ask = Some(Box::new(|s: &mut AppState| {
            s.refresh_harness_library();
            Ok(())
        }));
    }
    let mut wizard = None;
    for n in shown(&w.collapsed, &nodes) {
        let key = n.key();
        ui.horizontal(|ui| {
            ui.add_space(n.depth as f32 * 14.0);
            let closed = w.collapsed.contains(&key);
            if n.parent {
                if ui
                    .small_button(if closed { "+" } else { "−" })
                    .on_hover_text(i.tr("Expand or collapse"))
                    .clicked()
                {
                    if closed {
                        w.collapsed.remove(&key);
                    } else {
                        w.collapsed.insert(key.clone());
                    }
                }
            } else {
                ui.add_space(18.0);
            }
            let on = w.place == n.place;
            let level = n.place.last().map_or("", |(l, _)| l.label());
            let r = ui
                .selectable_label(on, i.tr(&n.name))
                .on_hover_text(i.tr(n.category.as_ref().map_or(level, |c| c.item_type.label())));
            if r.clicked() || r.secondary_clicked() {
                w.choose_place(n.place.clone());
            }
            let Some(c) = &n.category else { return };
            let key = c.key();
            r.context_menu(|ui| {
                if ui.button(i.tr("New part…")).clicked() {
                    wizard = Some(new_part(&cats, Some(&key)));
                    ui.close();
                }
                if ui.button(i.tr("New sub-category…")).clicked() {
                    w.new_category = Some(NewCategory {
                        name: String::new(),
                        item_type: c.item_type,
                        below: true,
                    });
                    ui.close();
                }
                if ui.button(i.tr("Rename category…")).clicked() {
                    w.rename = Some(c.name().to_string());
                    ui.close();
                }
                if ui.button(i.tr("Delete category")).clicked() {
                    let k = key.clone();
                    *ask = Some(Box::new(move |s: &mut AppState| {
                        s.delete_harness_category(&k)
                    }));
                    ui.close();
                }
                if ui.button(i.tr("Export category…")).clicked() {
                    *ask = Some(export(Scope::Category(key.clone())));
                    ui.close();
                }
            });
        });
    }
    if wizard.is_some() {
        state.harness_dialog = wizard;
    }
    // Parts in no category yet: made in the schematic module's parts management (HLIB-005).
    if !state.harness_category_parts("").is_empty() {
        let none = vec![(ct::Level::Type, String::new())];
        let on = w.place == none;
        if ui
            .selectable_label(on, i.tr("Parts in no category"))
            .clicked()
        {
            w.choose_place(none);
        }
    }
    ui.separator();
    if ui
        .button(i.tr("Reload categories"))
        .on_hover_text(i.tr("Shows what others changed and files parts without a category under their type and supplier"))
        .clicked()
    {
        *ask = Some(Box::new(|s: &mut AppState| s.reload_harness_categories()));
    }
    if ui.button(i.tr("New category…")).clicked() {
        w.new_category = Some(NewCategory {
            name: String::new(),
            item_type: ItemType::Connector,
            below: false,
        });
    }
    if let Some(n) = &mut w.new_category {
        egui::Grid::new("harness_new_category").show(ui, |ui| {
            let l = ui.label(i.tr("Name"));
            ui.add(text_field(&mut n.name, 180.0)).labelled_by(l.id);
            ui.end_row();
            ui.label(i.tr("Part type"));
            egui::ComboBox::from_id_salt("harness_category_type")
                .selected_text(i.tr(n.item_type.label()))
                .show_ui(ui, |ui| {
                    for t in ItemType::ALL {
                        ui.selectable_value(&mut n.item_type, *t, i.tr(t.label()));
                    }
                })
                .response
                .accessible_name(i.tr("Part type"));
            ui.end_row();
        });
        let parent: Vec<String> = match (&w.category, n.below) {
            (Some(k), true) => k.split('/').map(String::from).collect(),
            _ => Vec::new(),
        };
        let (name, t) = (n.name.clone(), n.item_type);
        ui.horizontal(|ui| {
            if ui.button(i.tr("Add")).clicked() {
                *ask = Some(Box::new(move |s: &mut AppState| {
                    s.add_harness_category(&parent, &name, t)?;
                    if let Some(w) = &mut s.harness_window {
                        w.new_category = None;
                    }
                    Ok(())
                }));
            }
            if ui.button(i.tr("Cancel")).clicked() {
                w.new_category = None;
            }
        });
    }
    if let (Some(name), Some(key)) = (&mut w.rename, w.category.clone()) {
        let mut cancel = false;
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("New name"));
            ui.add(text_field(name, 110.0)).labelled_by(l.id);
            if ui.button(i.tr("Rename")).clicked() {
                let path: Vec<String> = key.split('/').map(String::from).collect();
                let n = name.clone();
                *ask = Some(Box::new(move |s: &mut AppState| {
                    s.rename_harness_category(&path, &n)?;
                    if let Some(w) = &mut s.harness_window {
                        w.rename = None;
                        (w.category, w.place) = (None, Vec::new());
                    }
                    Ok(())
                }));
            }
            cancel = ui.button(i.tr("Cancel")).clicked();
        });
        if cancel {
            w.rename = None;
        }
    }
}

impl LibraryWindow {
    /// Lists the parts of category `key`.
    pub(crate) fn choose_category(&mut self, key: &str) {
        self.choose_place(vec![(ct::Level::Type, key.to_string())]);
    }

    /// Lists the parts at `place` of the category tree in place of a query's results.
    fn choose_place(&mut self, place: ct::Place) {
        self.category = place
            .iter()
            .find(|(l, _)| *l == ct::Level::Type)
            .map(|(_, key)| key.clone());
        self.place = place;
        self.results = None;
        self.rename = None;
        self.selected.clear();
        self.accept.clear();
    }

    /// Shows part `id`'s tab, or the library view. What was typed belongs to the tab left.
    pub fn show_part(&mut self, id: Option<ObjectId>) {
        if let Some(id) = id.filter(|id| !self.open.contains(id)) {
            self.open.push(id);
        }
        if self.part != id {
            self.fields.clear();
            self.functions = Default::default();
        }
        self.part = id;
    }
}

impl AppState {
    /// Closes part `id`'s tab; on a shared library its lock goes (HLIB-008).
    pub fn close_harness_part(&mut self, id: ObjectId) -> Result<(), String> {
        let Some(w) = &mut self.harness_window else {
            return Ok(());
        };
        w.open.retain(|x| *x != id);
        if w.part == Some(id) {
            w.show_part(None);
        }
        let keep = w.open.clone();
        self.release_harness_locks(&keep)
    }

    pub(crate) fn release_harness_locks(&mut self, keep: &[ObjectId]) -> Result<(), String> {
        if let Some(db) = self
            .harness_library
            .as_mut()
            .and_then(|l| l.db.session.sink_mut::<seized_store::ProjectDb>())
            .filter(|d| d.is_joined())
        {
            db.release_all_but(keep).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// Delete category (HLIB-033).
    pub fn delete_harness_category(&mut self, key: &str) -> Result<(), String> {
        let changes = lo::delete_category(self.library_doc()?, key)?;
        self.library_commit("Delete category", changes)?;
        if let Some(w) = &mut self.harness_window
            && w.category.as_deref() == Some(key)
        {
            (w.category, w.place) = (None, Vec::new());
        }
        Ok(())
    }

    /// Takes over what other users of a shared library changed, and a file library its
    /// writer has closed (HLIB-008: the waiting user gains full control).
    pub fn refresh_harness_library(&mut self) {
        let Some(lib) = &mut self.harness_library else {
            return;
        };
        if lib.read_only {
            self.take_over_harness_library();
            return;
        }
        let changed = lib
            .db
            .session
            .sink_mut::<seized_store::ProjectDb>()
            .filter(|d| d.is_joined())
            .map(seized_store::ProjectDb::refresh);
        match changed {
            Some(Ok(objects)) => lib.db.session.apply_external(objects),
            Some(Err(e)) => self.report_error(format!("Shared library: {e}")),
            None => {}
        }
    }

    fn take_over_harness_library(&mut self) {
        let Some(path) = self.harness_library_file() else {
            return;
        };
        let Ok(Some(guard)) = seized_store::harness_library::claim(&path) else {
            return;
        };
        // Read again: the user before may have changed anything.
        match seized_store::parts_store::PartsDb::open(&path, false) {
            Ok(db) => {
                let lib = self.harness_library.as_mut().expect("checked above");
                lib.db = db;
                lib.read_only = false;
                lib._guard = Some(guard);
                self.status = format!(
                    "{} {}",
                    self.i18n
                        .tr("The other user closed the library; you can edit it now:"),
                    lib.name
                );
            }
            Err(e) => self.report_error(format!("{}: {e}", path.display())),
        }
    }
}

/// The type every part of `ids` has, if it is one.
pub(crate) fn common_type(
    doc: &seized_core::object::Document,
    ids: &[ObjectId],
) -> Option<ItemType> {
    let mut types = ids.iter().filter_map(|id| doc.get(*id)).map(hl::item_type);
    let first = types.next()??;
    types.all(|t| t == Some(first)).then_some(first)
}
