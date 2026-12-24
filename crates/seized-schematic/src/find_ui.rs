//! Find and replace in the application (T3.17; spec EDT-035…041): the Find dialog, the
//! results window with its result list and Go to list, going to an entry and paging through
//! the entries, inserting selected objects, the counterpiece, replacing in selected entries
//! and editing them.

use crate::i18n::I18n;
use crate::state::AppState;
use eframe::egui;
use seized_core::PageType;
use seized_core::find::{GoTo, Hit, Pattern, Scope};
use seized_core::object::ObjectId;
use seized_core::value::Value;

/// The Find dialog (EDT-035).
#[derive(Debug, Clone, PartialEq)]
pub struct FindDialog {
    pub term: String,
    pub match_case: bool,
    pub whole: bool,
    pub scope: Scope,
    /// Only the pages selected in the navigator.
    pub selected_pages: bool,
    /// The page types searched (EDT-035: search location).
    pub page_types: Vec<PageType>,
    /// Only functions the function filter in use lets through (AUTO-041: FILTERSCHEME).
    pub filter_functions: bool,
    pub error: Option<String>,
}

impl Default for FindDialog {
    fn default() -> Self {
        FindDialog {
            term: String::new(),
            match_case: false,
            whole: false,
            scope: Scope::default(),
            selected_pages: false,
            page_types: PageType::ALL.to_vec(),
            filter_functions: false,
            error: None,
        }
    }
}

/// The Replace dialog (EDT-040).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReplaceDialog {
    pub find: String,
    pub with: String,
    pub match_case: bool,
    pub whole: bool,
    pub error: Option<String>,
}

/// The two lists of the results window (EDT-036).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum List {
    #[default]
    Results,
    GoTo,
}

/// The results window (EDT-036, EDT-039): the result list, accumulated over searches, and
/// the Go to list, filled anew by each Go to.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Results {
    pub open: bool,
    pub hits: Vec<Hit>,
    pub selected: Vec<usize>,
    /// The entry Next and Previous started from.
    pub cursor: Option<usize>,
    pub replace: Option<ReplaceDialog>,
    /// The list shown; Next and Previous go through it.
    pub list: List,
    /// The Go to list: placed functions.
    pub go_to: Vec<ObjectId>,
    pub go_to_cursor: Option<usize>,
    /// The 3D items the list was filled for: what is shown of a model view in it (P3D-049).
    pub go_to_items: Vec<ObjectId>,
    /// The language multilingual hits show in (EDT-036); empty: as found.
    pub language: String,
}

/// What hit `h` shows in `language` (EDT-036): its multilingual value's text in that
/// language where it has one, else the text found.
pub fn hit_text(
    doc: Option<&seized_core::object::Document>,
    h: &seized_core::find::Hit,
    language: &str,
) -> String {
    if language.is_empty() {
        return h.text.clone();
    }
    doc.and_then(|d| d.get(h.id))
        .and_then(|o| o.props.get(&h.key, h.slot))
        .and_then(Value::as_ml)
        .and_then(|m| m.get_exact(&seized_core::value::Lang::new(language)))
        .map_or_else(|| h.text.clone(), str::to_string)
}

impl AppState {
    /// Runs a search and adds what it finds to the result list (EDT-036: accumulating);
    /// how many entries it added.
    pub fn run_find(&mut self, d: &FindDialog) -> Result<usize, String> {
        if d.term.is_empty() {
            return Err("Enter what to find".into());
        }
        let c = self.completion();
        let order = self
            .page_index()
            .ok_or("no project is open")?
            .order()
            .to_vec();
        let mut scope = d.scope.clone();
        if d.selected_pages {
            scope.on_pages = self.selection();
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        // A hit on a page counts only when its page type is searched.
        let type_of = |id: ObjectId| -> Option<PageType> {
            let mut at = Some(id);
            while let Some(o) = at.and_then(|x| doc.get(x)) {
                if o.class == seized_core::props::class::PAGE {
                    return Some(seized_core::page::PageRef(o).page_type());
                }
                at = o.parent;
            }
            None
        };
        let hits: Vec<Hit> =
            seized_core::find::search(doc, &d.term, d.match_case, d.whole, &scope, &c, &order)
                .into_iter()
                .filter(|h| type_of(h.id).is_none_or(|t| d.page_types.contains(&t)))
                .filter(|h| {
                    !d.filter_functions
                        || doc.get(h.id).is_none_or(|o| {
                            o.class != seized_core::function::CLASS || self.function_visible(o)
                        })
                })
                .collect();
        let before = self.results.hits.len();
        for h in hits {
            if !self.results.hits.contains(&h) {
                self.results.hits.push(h);
            }
        }
        self.results.open = true;
        let added = self.results.hits.len() - before;
        self.status = format!("{added} {}", self.i18n.tr("entries found"));
        Ok(added)
    }

    /// Whether page `page` or an object on it is an entry of the result list (PAGE-010).
    pub fn results_on_page(&self, page: ObjectId) -> bool {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return false;
        };
        self.results
            .hits
            .iter()
            .any(|h| h.id == page || doc.get(h.id).is_some_and(|o| o.parent == Some(page)))
    }

    /// Shows entry `k` (EDT-038: Go to (graphic)): a placed object on its page, selected;
    /// a page opened; other entries stay.
    pub fn go_to_result(&mut self, k: usize) -> Result<(), String> {
        let hit = self.results.hits.get(k).ok_or("no such entry")?.clone();
        self.results.cursor = Some(k);
        self.go_to_object(hit.id)
    }

    /// Opens the page of `id` with it selected (a function, a text), or the page `id` is.
    pub fn go_to_object(&mut self, id: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc.get(id).ok_or("the object no longer exists")?;
        if seized_core::placement3d::layout_space_of(doc, o).is_some() {
            return self.go_to_items_3d(&[id]);
        }
        if o.class == seized_core::function::CLASS {
            return self.go_to_function(id);
        }
        // EDT-038: a connection by its first definition point, else its source function.
        if o.class == seized_core::connection::CLASS {
            return self.go_to_connection(id);
        }
        if o.class == seized_core::props::class::PAGE {
            self.open_page(id);
            return Ok(());
        }
        // EDT-032: pre-planning and layout spaces are searched too.
        if o.class == seized_core::segments::CLASS {
            self.preplanning_nav.selected = vec![id];
            if !crate::dock::contains(&self.dock, crate::dock::Tab::Preplanning) {
                crate::dock::toggle_panel(
                    &mut self.dock,
                    &mut self.flyouts,
                    crate::dock::Tab::Preplanning,
                );
            }
            return Ok(());
        }
        if o.class == seized_core::layout_space::CLASS {
            return self.open_layout_space(id);
        }
        let page = o
            .parent
            .filter(|p| {
                doc.get(*p)
                    .is_some_and(|x| x.class == seized_core::props::class::PAGE)
            })
            .ok_or("The entry is not on a page")?;
        let at = seized_core::graphics::shape_of(o).map(|s| s.bounds().min);
        self.open_page(page);
        self.element_selection.page = Some(page);
        self.element_selection.ids = [id].into_iter().collect();
        if let Some(at) = at {
            self.jump_to(page, at, false)?;
        }
        Ok(())
    }

    /// Goes to the next (`step` 1) or previous (-1) entry of the list shown.
    pub fn step_list(&mut self, step: i64) -> Result<(), String> {
        match self.results.list {
            List::Results => self.step_result(step),
            List::GoTo => self.step_go_to(step),
        }
    }

    /// Fills the Go to list from function `id` (EDT-036: cleared first) and shows it; the
    /// cursor stands on `id`, so Next goes on from there.
    pub fn fill_go_to(&mut self, id: ObjectId, which: GoTo) -> Result<usize, String> {
        let c = self.completion();
        let order = self
            .page_index()
            .ok_or("no project is open")?
            .order()
            .to_vec();
        let doc = &self.session().ok_or("no project is open")?.doc;
        if doc.get(id).is_none_or(|o| !go_to_subject(o)) {
            return Err("Select a function".into());
        }
        let list = seized_core::find::go_to_list(doc, id, which, &c, &order);
        self.results.go_to_items = seized_core::find::device_items(doc, id, &c);
        self.results.go_to_cursor = list.iter().position(|x| *x == id);
        self.results.go_to = list;
        self.results.list = List::GoTo;
        self.results.open = true;
        Ok(self.results.go_to.len())
    }

    /// Shows the Go to list with `list`, standing on its first entry.
    pub fn show_go_to_list(&mut self, list: Vec<ObjectId>) {
        self.results.go_to_cursor = (!list.is_empty()).then_some(0);
        self.results.go_to_items.clear();
        self.results.go_to = list;
        self.results.list = List::GoTo;
        self.results.open = true;
    }

    /// Goes forward (`step` 1) or back (-1) through the Go to list.
    pub fn step_go_to(&mut self, step: i64) -> Result<(), String> {
        let len = self.results.go_to.len() as i64;
        let next = match self.results.go_to_cursor {
            None if len > 0 => 0,
            None => return Err("The Go to list is empty".into()),
            Some(at) => at as i64 + step,
        };
        if !(0..len).contains(&next) {
            return Err("No more entries".into());
        }
        self.go_to_entry(next as usize)
    }

    /// Goes to entry `k` of the Go to list; of a model view, what shows the list's 3D items
    /// is highlighted (P3D-049).
    pub fn go_to_entry(&mut self, k: usize) -> Result<(), String> {
        let id = *self.results.go_to.get(k).ok_or("No more entries")?;
        self.results.go_to_cursor = Some(k);
        self.go_to_object(id)?;
        let items = &self.results.go_to_items;
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Ok(());
        };
        let is_view = doc
            .get(id)
            .is_some_and(|o| o.class == seized_core::model_view::CLASS);
        if is_view && !items.is_empty() {
            let shown = seized_core::model_view::representation(doc, id, items);
            self.element_selection.ids = shown.into_iter().collect();
        }
        Ok(())
    }

    /// Goes to the counterpiece of function `id` (EDT-038): no list is filled.
    pub fn go_to_counterpiece(&mut self, id: ObjectId) -> Result<(), String> {
        let c = self.completion();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let to = seized_core::find::counterpiece(doc, id, &c)
            .ok_or("The function has no counterpiece")?;
        self.go_to_object(to)
    }

    /// The object Go to and the counterpiece start from: the component selected on the
    /// page (or an interruption point or structure box, EDT-028, EDT-036), else the one
    /// function selected in the device navigator.
    pub fn go_to_source(&self) -> Option<ObjectId> {
        self.selected_component()
            .or_else(|| {
                let page = self.element_selection.page?;
                self.selected_elements(page)
                    .into_iter()
                    .find(go_to_subject)
                    .map(|o| o.id)
            })
            .or(match self.device_nav.selected[..] {
                [one] => Some(one),
                _ => None,
            })
    }

    /// What "Insert into the search results" takes: the elements selected on the page, else
    /// the functions selected in the device navigator, else the pages selected in the page
    /// navigator.
    pub fn insertable(&self) -> Vec<ObjectId> {
        if let Some(page) = self.element_selection.page {
            let on_page: Vec<ObjectId> = self
                .selected_elements(page)
                .into_iter()
                .map(|o| o.id)
                .collect();
            if !on_page.is_empty() {
                return on_page;
            }
        }
        if !self.device_nav.selected.is_empty() {
            return self.device_nav.selected.clone();
        }
        self.selection()
    }

    /// Adds objects `ids` to the result list (EDT-036, FUN-014): a function by its DT, a
    /// text by its content, a page by its name, anything else by its kind; how many were
    /// new.
    pub fn insert_into_results(&mut self, ids: &[ObjectId]) -> Result<usize, String> {
        let c = self.completion();
        let fmt = self.display_format();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let hits: Vec<Hit> = ids
            .iter()
            .filter_map(|id| doc.get(*id))
            .map(|o| {
                let (key, text) = if o.class == seized_core::function::CLASS {
                    let f = seized_core::function::Function(o);
                    let dt = f.device_tag(&c.syntax);
                    let text = if dt.is_empty() {
                        f.definition()
                            .map(|d| d.name().to_string())
                            .unwrap_or_default()
                    } else {
                        dt
                    };
                    (seized_core::identifier::Block::Device.key(), text)
                } else if o.class == seized_core::props::class::PAGE {
                    let page = seized_core::page::PageRef(o);
                    ("page_name", page.name().to_string())
                } else if o.class == seized_core::props::class::TEXT {
                    let key = seized_core::text::CONTENT_KEY;
                    (key, o.get(key).map(|v| v.display(&fmt)).unwrap_or_default())
                } else {
                    let kind = seized_core::graphics::kind_name(o);
                    ("", self.i18n.tr(kind).to_string())
                };
                Hit {
                    id: o.id,
                    key: key.to_string(),
                    slot: 0,
                    text,
                }
            })
            .collect();
        let before = self.results.hits.len();
        for h in hits {
            if !self.results.hits.iter().any(|x| x.id == h.id) {
                self.results.hits.push(h);
            }
        }
        self.results.list = List::Results;
        self.results.open = true;
        Ok(self.results.hits.len() - before)
    }

    /// Edits the selected entries (EDT-041) as a navigator's selection is edited
    /// (EDT-042, [`AppState::edit_properties`]).
    pub fn edit_entries(&mut self) -> Result<(), String> {
        let ids: Vec<ObjectId> = self
            .results
            .selected
            .iter()
            .filter_map(|k| self.results.hits.get(*k).map(|h| h.id))
            .collect();
        self.edit_properties(ids)
    }

    /// Goes to the next (`step` 1) or previous (-1) placed entry (EDT-036): project, page
    /// and unplaced entries are passed over.
    pub fn step_result(&mut self, step: i64) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let placed: Vec<usize> = self
            .results
            .hits
            .iter()
            .enumerate()
            .filter(|(_, h)| {
                doc.get(h.id).is_some_and(|o| {
                    o.class != seized_core::props::class::PAGE
                        && o.parent
                            .and_then(|p| doc.get(p))
                            .is_some_and(|p| p.class == seized_core::props::class::PAGE)
                })
            })
            .map(|(k, _)| k)
            .collect();
        let next = match self.results.cursor {
            None => placed.first().copied(),
            Some(at) if step > 0 => placed.iter().copied().find(|k| *k > at),
            Some(at) => placed.iter().rev().copied().find(|k| *k < at),
        };
        match next {
            Some(k) => self.go_to_result(k),
            None => Err("No more entries".into()),
        }
    }

    /// Replaces in the selected entries (EDT-040) as one step; how many changed. The
    /// replaced text is not translated: other languages stay as they were.
    pub fn replace_in_results(&mut self, d: &ReplaceDialog) -> Result<usize, String> {
        use seized_core::command::Change;
        use seized_core::placeholder as ph;
        let pattern = Pattern::new(&d.find, d.match_case, d.whole);
        let chosen: Vec<Hit> = self
            .results
            .selected
            .iter()
            .filter_map(|k| self.results.hits.get(*k).cloned())
            .collect();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut changes = Vec::new();
        let mut changed = Vec::new();
        // Placeholder objects keep all their texts in one value: several entries of one
        // are written one after the other.
        let mut placeholders: std::collections::HashMap<ObjectId, seized_core::object::Object> =
            Default::default();
        for h in &chosen {
            // A function definition is chosen, not typed: its entry shows the name, the
            // property holds a key that no text replacement may touch.
            if h.key == seized_core::function::DEFINITION_KEY {
                continue;
            }
            let Some(o) = doc.get(h.id) else { continue };
            if h.key == ph::DATA_KEY {
                let o = placeholders.entry(h.id).or_insert_with(|| o.clone());
                let data = ph::Data::of(o);
                let at = usize::from(h.slot);
                let made = data
                    .texts()
                    .get(at)
                    .and_then(|t| pattern.replace(t, &d.with))
                    .and_then(|t| data.set_text(o, at, &t));
                for c in made.into_iter().flatten() {
                    if let Change::SetProp {
                        key,
                        value: Some(v),
                        ..
                    } = &c
                    {
                        o.props.insert_raw(key, 0, v.clone());
                    }
                    changes.push(c);
                    if !changed.contains(h) {
                        changed.push(h.clone());
                    }
                }
                continue;
            }
            let new = match o.props.get(&h.key, h.slot) {
                Some(Value::Text(t)) => pattern.replace(t, &d.with).map(Value::Text),
                Some(Value::MlText(m)) => {
                    let mut m = m.clone();
                    let mut any = false;
                    for t in m.0.values_mut() {
                        if let Some(r) = pattern.replace(t, &d.with) {
                            *t = r;
                            any = true;
                        }
                    }
                    any.then_some(Value::MlText(m))
                }
                _ => None,
            };
            if let Some(v) = new {
                changes.push(Change::SetProp {
                    id: h.id,
                    key: h.key.clone(),
                    slot: h.slot,
                    value: Some(v),
                });
                changed.push(h.clone());
            }
        }
        let n = changed.len();
        if n > 0 {
            let label = self.i18n.tr("Replace").to_string();
            let p = self.project.as_mut().ok_or("no project is open")?;
            p.session
                .commit(&label, changes)
                .map_err(|e| e.to_string())?;
        }
        // The entries show the texts as they are now.
        let doc = &self.session().ok_or("no project is open")?.doc;
        let c = self.completion();
        let fmt = self.display_format();
        let fresh: Vec<(usize, String)> = self
            .results
            .hits
            .iter()
            .enumerate()
            .filter(|(_, h)| changed.contains(h))
            .filter_map(|(k, h)| {
                let o = doc.get(h.id)?;
                let text = if h.key == seized_core::identifier::Block::Device.key() {
                    if o.class == seized_core::function::CLASS {
                        seized_core::function::Function(o).device_tag(&c.syntax)
                    } else {
                        let blocks = seized_core::device_tag::blocks_of(o);
                        seized_core::device_tag::full(&blocks, &c.syntax)
                    }
                } else if h.key == ph::DATA_KEY {
                    let texts = ph::Data::of(o).texts();
                    texts.get(usize::from(h.slot))?.clone()
                } else {
                    o.props
                        .get(&h.key, h.slot)
                        .map(|v| v.display(&fmt))
                        .unwrap_or_default()
                };
                Some((k, text))
            })
            .collect();
        for (k, text) in fresh {
            self.results.hits[k].text = text;
        }
        self.status = format!("{n} {}", self.i18n.tr("entries replaced"));
        Ok(n)
    }
}

/// The Find dialog; true when it closes.
pub fn find_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut FindDialog) -> bool {
    // EDT-035: the filter for functions, the device navigator's.
    ui.horizontal(|ui| {
        ui.checkbox(
            &mut d.filter_functions,
            i.tr("Only functions of the filter"),
        );
        let out = crate::filter_ui::selector(ui, i, "find", &mut state.function_filter);
        if let Some(chosen) = &out.activate {
            d.filter_functions = chosen.is_some();
        }
        crate::filter_ui::apply_selector(state, crate::filter_ui::FilterTarget::Functions, out);
    });
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Find what"));
        let r = ui.text_edit_singleline(&mut d.term).labelled_by(l.id);
        // Typing goes on here unless another field was chosen.
        if ui.memory(|m| m.focused().is_none()) {
            r.request_focus();
        }
        // EDT-034, EDT-035: the wildcards.
        ui.menu_button("*?", |ui| {
            for (sign, name) in [
                ("*", "Any text"),
                ("?", "One character"),
                ("#", "One digit"),
                ("[a-z]", "One character of a set"),
                ("[?]", "The character itself"),
            ] {
                if ui.button(format!("{sign}   {}", i.tr(name))).clicked() {
                    d.term.push_str(sign);
                    ui.close();
                }
            }
        })
        .response
        .on_hover_text(i.tr("Insert a wildcard"));
    });
    ui.horizontal(|ui| {
        ui.checkbox(&mut d.match_case, i.tr("Match case"));
        ui.checkbox(&mut d.whole, i.tr("Find whole texts only"));
    });
    ui.separator();
    ui.strong(i.tr("Search in"));
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut d.scope.dt, i.tr("Device tag"))
            .on_hover_text(i.tr(
                "Also the names of interruption points and potentials, connection designations and PLC addresses",
            ));
        ui.checkbox(&mut d.scope.properties, i.tr("All properties"));
        ui.checkbox(&mut d.scope.placeholders, i.tr("Placeholder objects"));
        ui.checkbox(&mut d.scope.planning, i.tr("Pre-planning"));
        ui.checkbox(&mut d.scope.texts, i.tr("Texts"));
        ui.checkbox(&mut d.scope.pages, i.tr("Page data"));
        ui.checkbox(&mut d.scope.project, i.tr("Project data"));
    });
    ui.strong(i.tr("Search location"));
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut d.selected_pages, i.tr("Selected pages only"));
        ui.checkbox(&mut d.scope.unplaced, i.tr("Unplaced functions"));
        ui.checkbox(&mut d.scope.layout_space, i.tr("Layout spaces"));
        ui.checkbox(&mut d.scope.hidden_options, i.tr("Hidden project options"));
    });
    ui.horizontal_wrapped(|ui| {
        for t in PageType::ALL {
            let mut on = d.page_types.contains(&t);
            if ui.checkbox(&mut on, i.tr(t.label())).changed() {
                if on {
                    d.page_types.push(t);
                } else {
                    d.page_types.retain(|x| *x != t);
                }
            }
        }
    });
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "Find") {
        Some(true) => match state.run_find(d) {
            Ok(_) => true,
            Err(e) => {
                d.error = Some(e);
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

/// The results window (EDT-036, EDT-039), while open.
pub fn results_window(state: &mut AppState, ctx: &egui::Context) {
    if !state.results.open {
        return;
    }
    let i = state.i18n.clone();
    let title = format!("{}: {}", i.tr("Search results"), state.project_name());
    let mut open = true;
    egui::Window::new(title)
        .id(egui::Id::unique("search_results"))
        .open(&mut open)
        .default_width(560.0)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut state.results.list, List::Results, i.tr("Result list"));
                ui.selectable_value(&mut state.results.list, List::GoTo, i.tr("Go to list"));
            });
            ui.separator();
            if state.results.list == List::GoTo {
                go_to_list_ui(state, ui, &i);
                return;
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button(i.tr("Find…")).clicked() {
                    state.dialog = Some(crate::state::Dialog::Find(Box::default()));
                }
                let any = !state.results.selected.is_empty();
                if ui
                    .add_enabled(any, egui::Button::new(i.tr("Replace…")))
                    .clicked()
                {
                    let first = state.results.selected[0];
                    let text = state
                        .results
                        .hits
                        .get(first)
                        .map(|h| h.text.clone())
                        .unwrap_or_default();
                    state.results.replace = Some(ReplaceDialog {
                        find: text,
                        ..Default::default()
                    });
                }
                if ui
                    .add_enabled(any, egui::Button::new(i.tr("Go to (graphic)")))
                    .clicked()
                {
                    let k = state.results.selected[0];
                    if let Err(e) = state.go_to_result(k) {
                        state.status = e;
                    }
                }
                if ui
                    .add_enabled(any, egui::Button::new(i.tr("Delete selected")))
                    .clicked()
                {
                    let mut chosen = std::mem::take(&mut state.results.selected);
                    chosen.sort_unstable();
                    for k in chosen.into_iter().rev() {
                        if k < state.results.hits.len() {
                            state.results.hits.remove(k);
                        }
                    }
                    state.results.cursor = None;
                }
                if ui.button(i.tr("Delete all")).clicked() {
                    state.results.hits.clear();
                    state.results.selected.clear();
                    state.results.cursor = None;
                }
                if ui
                    .add_enabled(any, egui::Button::new(i.tr("Properties…")))
                    .clicked()
                    && let Err(e) = state.edit_entries()
                {
                    state.status = e;
                }
                if ui
                    .button(i.tr("Insert selection"))
                    .on_hover_text(
                        i.tr("Add the objects selected on the page or in a navigator to the list"),
                    )
                    .clicked()
                {
                    let ids = state.insertable();
                    if let Err(e) = state.insert_into_results(&ids) {
                        state.status = e;
                    }
                }
            });
            if let Some(mut r) = state.results.replace.take() {
                let mut keep = true;
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    egui::Grid::new("replace").num_columns(2).show(ui, |ui| {
                        for (label, value) in
                            [("Find what", &mut r.find), ("Replace with", &mut r.with)]
                        {
                            let l = ui.label(i.tr(label));
                            ui.text_edit_singleline(value).labelled_by(l.id);
                            ui.end_row();
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut r.match_case, i.tr("Match case"));
                        ui.checkbox(&mut r.whole, i.tr("Find whole texts only"));
                    });
                    crate::backstage::show_error(ui, &r.error);
                    match crate::app::ok_cancel(ui, &i, "Replace") {
                        Some(true) => match state.replace_in_results(&r) {
                            Ok(_) => keep = false,
                            Err(e) => r.error = Some(e),
                        },
                        Some(false) => keep = false,
                        None => {}
                    }
                });
                if keep {
                    state.results.replace = Some(r);
                }
            }
            ui.separator();
            // EDT-036: the text language of the list.
            let languages = state.translation_languages();
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Text language"));
                let as_found = i.tr("As found").to_string();
                let shown = if state.results.language.is_empty() {
                    as_found.clone()
                } else {
                    state.results.language.clone()
                };
                egui::ComboBox::from_id_salt("results_language")
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut state.results.language, String::new(), as_found);
                        for lang in &languages {
                            ui.selectable_value(&mut state.results.language, lang.clone(), lang);
                        }
                    })
                    .response
                    .labelled_by(l.id);
            });
            let names = |class: &str, key: &str| -> String {
                seized_core::props::PropertyRegistry::shared()
                    .get(class, key)
                    .map_or_else(|| key.to_string(), |d| i.tr(&d.name).to_string())
            };
            egui::ScrollArea::vertical()
                .max_height(360.0)
                .show(ui, |ui| {
                    egui::Grid::new("results")
                        .striped(true)
                        .num_columns(3)
                        .show(ui, |ui| {
                            ui.strong(i.tr("Found"));
                            ui.strong(i.tr("Property"));
                            ui.strong(i.tr("Page"));
                            ui.end_row();
                            let doc = state.session().map(|s| &s.doc);
                            let rows: Vec<(String, String, String)> = state
                                .results
                                .hits
                                .iter()
                                .map(|h| {
                                    let class = doc
                                        .and_then(|d| d.get(h.id))
                                        .map(|o| o.class.clone())
                                        .unwrap_or_default();
                                    let page = doc
                                        .and_then(|d| {
                                            let o = d.get(h.id)?;
                                            let p = if o.class == seized_core::props::class::PAGE {
                                                o
                                            } else {
                                                d.get(o.parent?)?
                                            };
                                            (p.class == seized_core::props::class::PAGE).then(
                                                || seized_core::page::PageRef(p).name().to_string(),
                                            )
                                        })
                                        .unwrap_or_default();
                                    (
                                        hit_text(doc, h, &state.results.language),
                                        names(&class, &h.key),
                                        page,
                                    )
                                })
                                .collect();
                            for (k, (text, key, page)) in rows.into_iter().enumerate() {
                                let on = state.results.selected.contains(&k);
                                let r = ui.selectable_label(on, text);
                                if r.clicked() {
                                    if ui.input(|inp| inp.modifiers.command) {
                                        if on {
                                            state.results.selected.retain(|x| *x != k);
                                        } else {
                                            state.results.selected.push(k);
                                        }
                                    } else {
                                        state.results.selected = vec![k];
                                    }
                                }
                                if r.double_clicked()
                                    && let Err(e) = state.go_to_result(k)
                                {
                                    state.status = e;
                                }
                                ui.label(key);
                                ui.label(page);
                                ui.end_row();
                            }
                        });
                });
        });
    if !open {
        state.results.open = false;
    }
}

/// The Go to list (EDT-036): its functions with their page; Back and Forward go through it.
fn go_to_list_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n) {
    ui.horizontal(|ui| {
        for (label, step) in [("Back", -1), ("Forward", 1)] {
            if ui
                .add_enabled(
                    !state.results.go_to.is_empty(),
                    egui::Button::new(i.tr(label)),
                )
                .clicked()
                && let Err(e) = state.step_go_to(step)
            {
                state.status = e;
            }
        }
    });
    let c = state.completion();
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return;
    };
    let rows: Vec<(ObjectId, String, String, String)> = state
        .results
        .go_to
        .iter()
        .filter_map(|id| {
            let o = doc.get(*id)?;
            let f = seized_core::function::Function(o);
            // EDT-036: a 3D placement by its layout space.
            if let Some(space) = seized_core::placement3d::layout_space_of(doc, o) {
                let space = doc.get(space).map(seized_core::layout_space::label);
                return Some((
                    *id,
                    seized_core::devices3d::label(doc, o),
                    f.definition()
                        .map(|d| d.name().to_string())
                        .unwrap_or_default(),
                    format!(
                        "{} ({})",
                        space.unwrap_or_default(),
                        i.tr("Part placement (3D)")
                    ),
                ));
            }
            let page = o
                .parent
                .and_then(|p| doc.get(p))
                .map(|p| seized_core::page::PageRef(p).name().to_string())
                .unwrap_or_default();
            // P3D-049: a model view by its name.
            if o.class == seized_core::model_view::CLASS {
                return Some((
                    *id,
                    o.text(seized_core::model_view::NAME_KEY).to_string(),
                    i.tr("Model view").to_string(),
                    format!(
                        "{page} ({})",
                        i.tr(seized_core::PageType::PanelLayout.label())
                    ),
                ));
            }
            // EDT-037: a report placeholder shows its text and its page's type.
            if o.class == seized_core::props::class::TEXT {
                let text = o
                    .get(seized_core::text::CONTENT_KEY)
                    .and_then(Value::as_ml)
                    .and_then(|m| m.get(&state.lang, &state.lang))
                    .unwrap_or_default()
                    .to_string();
                return Some((
                    *id,
                    text,
                    i.tr("Report placeholder").to_string(),
                    format!("{page} ({})", i.tr(seized_core::PageType::Report.label())),
                ));
            }
            Some((
                *id,
                f.device_tag(&c.syntax),
                f.definition()
                    .map(|d| d.name().to_string())
                    .unwrap_or_default(),
                format!("{page} ({})", i.tr(f.representation().label())),
            ))
        })
        .collect();
    let mut go = None;
    egui::ScrollArea::vertical()
        .max_height(360.0)
        .show(ui, |ui| {
            egui::Grid::new("go_to_list")
                .striped(true)
                .num_columns(3)
                .show(ui, |ui| {
                    ui.strong(i.tr("DT"));
                    ui.strong(i.tr("Function definition"));
                    ui.strong(i.tr("Page"));
                    ui.end_row();
                    for (k, (_, dt, def, page)) in rows.iter().enumerate() {
                        let on = state.results.go_to_cursor == Some(k);
                        if ui.selectable_label(on, dt).double_clicked() {
                            go = Some(k);
                        }
                        ui.label(def);
                        ui.label(page);
                        ui.end_row();
                    }
                });
        });
    if let Some(k) = go
        && let Err(e) = state.go_to_entry(k)
    {
        state.status = e;
    }
}

/// Whether Go to and the counterpiece start from `o`: a function, an interruption point, a
/// structure box or a segment's placement (PRE-023).
fn go_to_subject(o: &seized_core::object::Object) -> bool {
    o.class == seized_core::function::CLASS
        || seized_core::interruption::is(o)
        || o.class == seized_core::boxes::STRUCTURE_BOX_CLASS
        || seized_core::segment_graphics::is(o)
        // EDT-038: a report entry stands for the object it was read from.
        || !o.text(seized_core::report::SOURCE_KEY).is_empty()
        // P3D-049: what a model view shows, for its 3D item.
        || !o.text(seized_core::model_view::ITEM_KEY).is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_geom::pt;

    #[test]
    fn hits_show_in_the_chosen_language() {
        // EDT-036: the result list's text language is switchable.
        use seized_core::value::{Lang, MlText};
        let mut doc = seized_core::object::Document::new();
        let mut o = seized_core::object::Object::new(seized_core::props::class::PAGE);
        let mut m = MlText::single(Lang::new("en"), "Motor");
        m.set(Lang::new("de"), "Motor DE");
        o.props.insert_raw("page_description", 0, Value::MlText(m));
        let id = o.id;
        doc.insert(o);
        let h = seized_core::find::Hit {
            id,
            key: "page_description".into(),
            slot: 0,
            text: "Motor".into(),
        };
        assert_eq!(hit_text(Some(&doc), &h, ""), "Motor");
        assert_eq!(hit_text(Some(&doc), &h, "de"), "Motor DE");
        assert_eq!(hit_text(Some(&doc), &h, "fr"), "Motor", "as found");
    }

    #[test]
    fn found_entries_are_visited_and_replaced() {
        // EDT-036: results accumulate and Next goes through the placed entries; EDT-040:
        // replacing "Motor" with "Drive" changes only the selected entries.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        for (y, text) in [(200.0, "Motor one"), (100.0, "Motor two"), (50.0, "Pump")] {
            let (_, c) = seized_core::text::new_text(
                page,
                pt(20.0, y),
                [(
                    seized_core::text::CONTENT_KEY,
                    Value::MlText(seized_core::value::MlText::single(s.lang.clone(), text)),
                )],
            );
            s.commit_on_page(page, "text".into(), vec![c]).unwrap();
        }
        let d = FindDialog {
            term: "motor".into(),
            ..Default::default()
        };
        assert_eq!(s.run_find(&d).unwrap(), 2);
        assert_eq!(s.run_find(&d).unwrap(), 0, "accumulating, no doubles");
        assert_eq!(s.results.hits[0].text, "Motor one", "top first");
        s.step_result(1).unwrap();
        assert_eq!(s.results.cursor, Some(0));
        s.step_result(1).unwrap();
        assert_eq!(s.results.cursor, Some(1));
        assert!(s.step_result(1).is_err(), "the last");
        assert_eq!(s.element_selection.ids.len(), 1, "the entry is selected");
        s.results.selected = vec![0];
        let n = s
            .replace_in_results(&ReplaceDialog {
                find: "Motor".into(),
                with: "Drive".into(),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(n, 1);
        assert_eq!(s.results.hits[0].text, "Drive one");
        assert_eq!(s.results.hits[1].text, "Motor two", "not selected");
        // Excluding the page type finds nothing.
        let none = FindDialog {
            term: "pump".into(),
            page_types: vec![PageType::Graphics],
            ..Default::default()
        };
        assert_eq!(s.run_find(&none).unwrap(), 0);
    }

    /// A coil K1 with two NO contacts on page "1", and an empty page "2".
    fn coil_with_contacts(s: &mut AppState) -> (ObjectId, ObjectId, Vec<ObjectId>) {
        let page = s
            .create_page("1", PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let other = s
            .create_page("2", PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let mut ids = Vec::new();
        for (x, number) in [(100.0, 1), (200.0, 4), (300.0, 4)] {
            ids.push(
                s.place_symbol(
                    page,
                    pt(x, 200.0),
                    "IEC_Symbol",
                    number,
                    seized_core::symbol::VariantName::A,
                )
                .unwrap(),
            );
        }
        s.set_property(
            &ids,
            seized_core::identifier::Block::Device.key(),
            0,
            Some(Value::Text("K1".into())),
        )
        .unwrap();
        (page, other, ids)
    }

    #[test]
    fn go_to_lists_counterpieces_and_inserted_entries() {
        // EDT-036 acceptance: cross-referenced on a contact lists the coil, both contacts and
        // itself; EDT-038 acceptance: the counterpiece of a contact is its coil.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let (page, _, ids) = coil_with_contacts(&mut s);
        s.element_selection.page = Some(page);
        s.element_selection.ids = [ids[1]].into_iter().collect();
        assert_eq!(s.go_to_source(), Some(ids[1]));
        assert_eq!(s.fill_go_to(ids[1], GoTo::CrossReferenced).unwrap(), 3);
        assert_eq!(s.results.list, List::GoTo);
        assert_eq!(s.results.go_to, ids, "left to right");
        s.step_list(1).unwrap();
        assert_eq!(
            s.element_selection.ids.iter().copied().collect::<Vec<_>>(),
            [ids[2]]
        );
        assert!(s.step_go_to(1).is_err(), "the last");
        s.go_to_counterpiece(ids[2]).unwrap();
        assert_eq!(
            s.element_selection.ids.iter().copied().collect::<Vec<_>>(),
            [ids[0]]
        );
        // EDT-036: the selection goes into the result list, once.
        let chosen = s.insertable();
        assert_eq!(chosen, [ids[0]]);
        assert_eq!(s.insert_into_results(&chosen).unwrap(), 1);
        assert_eq!(s.insert_into_results(&chosen).unwrap(), 0);
        assert_eq!(s.results.hits[0].text, "-K1");
        assert_eq!(s.results.list, List::Results);
    }

    #[test]
    fn a_coil_shows_its_contacts_and_the_pdf_jumps_between_them() {
        // EDT-003 in the editor: the coil's cross-reference shows below its DT and follows
        // the project settings (EDT-015). PAGE-043: the PDF links each component three ways;
        // PAGE-047: simplified, once.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let (page, _, ids) = coil_with_contacts(&mut s);
        let xref_of = |s: &AppState, id: ObjectId| -> Vec<String> {
            s.page_content(page)
                .unwrap()
                .items
                .iter()
                .find(|it| {
                    it.id == id
                        && it
                            .placed
                            .as_ref()
                            .is_some_and(|p| p.property == seized_core::xref::KEY)
                })
                .and_then(|it| it.text.as_ref())
                .map(|t| t.lines.clone())
                .unwrap_or_default()
        };
        // EDT-007: a coil shows its contact image in its path, not the list.
        let image_of = |s: &AppState| -> Vec<String> {
            s.page_content(page)
                .unwrap()
                .items
                .iter()
                .filter(|it| {
                    it.id == ids[0]
                        && it.placed.is_none()
                        && it.layer == seized_core::layers::CROSS_REFERENCE_TEXTS
                })
                .filter_map(|it| it.text.as_ref())
                .flat_map(|t| t.lines.clone())
                .collect()
        };
        assert!(xref_of(&s, ids[0]).is_empty());
        let image = image_of(&s);
        assert_eq!(image.len(), 2, "{image:?}");
        assert!(image[0].ends_with(" /1.4") && image[1].ends_with(" /1.7"));
        // Without its contact image it lists its contacts.
        s.set_property(
            &[ids[0]],
            seized_core::contact_image::KEY,
            0,
            Some(Value::Text(seized_core::contact_image::NONE.into())),
        )
        .unwrap();
        assert!(image_of(&s).is_empty());
        assert_eq!(xref_of(&s, ids[0]), ["/1.4", "/1.7"]);
        assert!(
            xref_of(&s, ids[1]).is_empty(),
            "adopting its DT, it shows none"
        );
        s.set_setting(seized_core::xref::PER_LINE_SETTING, Value::Int(2))
            .unwrap();
        assert_eq!(xref_of(&s, ids[0]), ["/1.4 /1.7"]);
        // The PDF: the coil links on (1), the first contact three ways, the last two ways.
        let count =
            |bytes: &[u8], what: &[u8]| bytes.windows(what.len()).filter(|w| *w == what).count();
        let mut d = s.pdf_dialog();
        d.entire_project = true;
        let links = |s: &mut AppState, d: &mut crate::pdf_ui::PdfDialog, simplified: bool| {
            d.values.simplified_jumps = simplified;
            d.file = tmp.path().join("out.pdf").display().to_string();
            let (file, _) = s.export_pdf(d).unwrap();
            let bytes = std::fs::read(file).unwrap();
            // PAGE-043: each jump, rewritten in the file's update, goes there and frames
            // its target red.
            let jumps = count(&bytes, b"/S/GoTo");
            assert_eq!(count(&bytes, b"/Subtype/Square"), jumps);
            jumps
        };
        assert_eq!(links(&mut s, &mut d, false), 6);
        assert_eq!(links(&mut s, &mut d, true), 3);
    }

    #[test]
    fn an_embedded_contact_image_form_jumps_to_its_contacts() {
        // EDT-012 AC: choosing an embedded form turns the coil's contact image into the
        // form's table (the project keeps a copy of it); a reference leads to its contact.
        use seized_core::block_format::{BlockFormat, Element, PropertyElement};
        use seized_core::form::{Display, Form, PlaceholderText, Summation};
        use seized_core::format::Choice;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let (page, _, ids) = coil_with_contacts(&mut s);
        let mut form = Form::new("Image", seized_core::contact_image::FORM_TYPE);
        form.placeholders.push(PlaceholderText {
            at: seized_geom::pt(12.0, 50.0),
            element: "function".into(),
            index: 0,
            format: BlockFormat {
                elements: vec![Element::Property(PropertyElement {
                    path: Vec::new(),
                    key: seized_core::symbol::POINT_DESIGNATION.into(),
                    slot: 1,
                    options: Default::default(),
                })],
                ..Default::default()
            },
            size: 2.0,
            align: 0,
            angle: 0.0,
            summation: Summation::None.code(),
            add_up_in_row: false,
            replace_identical: false,
            all_connections: false,
            form_positions: 0,
            alignment_box: None,
            display: Display::Text.code(),
            graphic: None,
        });
        seized_store::forms_store::save(&s.forms_dir, &form).unwrap();
        assert_eq!(
            s.forms_named(seized_core::contact_image::FORM_TYPE),
            ["Distributed device list", "Image"],
            "the delivered form of the type and this one"
        );
        s.adopt_form("Image").unwrap();
        s.set_setting(
            seized_core::contact_image::IN_PATH_FORM_SETTING,
            Value::Text("Image".into()),
        )
        .unwrap();
        let jumps: Vec<ObjectId> = s
            .page_content(page)
            .unwrap()
            .items
            .iter()
            .filter(|it| it.id == ids[0])
            .filter_map(|it| it.jump)
            .collect();
        assert_eq!(jumps.len(), 2, "one per contact");
        assert!(jumps.iter().all(|j| ids[1..].contains(j)));
        s.go_to_function(jumps[0]).unwrap();
        assert!(s.element_selection.contains(jumps[0]));
        // The PDF: each reference jumps too, beside the components' own six.
        let mut d = s.pdf_dialog();
        d.entire_project = true;
        d.file = tmp.path().join("out.pdf").display().to_string();
        let (file, _) = s.export_pdf(&d).unwrap();
        let bytes = std::fs::read(file).unwrap();
        let jumps = bytes.windows(7).filter(|w| *w == b"/S/GoTo").count();
        assert_eq!(jumps, 6 + 2);
    }

    #[test]
    fn entries_of_one_kind_are_edited_together() {
        // EDT-041 acceptance: a page and a function together are refused; one function opens
        // its properties, pages the page properties, several functions the shared grid.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let (page, other, ids) = coil_with_contacts(&mut s);
        s.insert_into_results(&[ids[0], ids[1], page, other])
            .unwrap();
        s.results.selected = vec![0, 2];
        assert!(
            s.edit_entries()
                .unwrap_err()
                .contains("cannot be edited together")
        );
        s.results.selected = vec![0];
        s.edit_entries().unwrap();
        assert!(matches!(s.dialog, Some(crate::state::Dialog::Component(_))));
        s.dialog = None;
        s.results.selected = vec![2, 3];
        s.edit_entries().unwrap();
        assert!(matches!(
            &s.dialog,
            Some(crate::state::Dialog::PageProperties { ids, .. }) if ids.len() == 2
        ));
        s.dialog = None;
        s.results.selected = vec![0, 1];
        s.edit_entries().unwrap();
        assert!(matches!(
            &s.dialog,
            Some(crate::state::Dialog::BlockEdit(d)) if d.ids == [ids[0], ids[1]]
        ));
    }

    #[test]
    fn page_filters_on_placed_functions_and_results() {
        // PAGE-010: pages with a coil on them; pages in the search results.
        use seized_core::filter::{
            Criterion, Filter, IN_RESULTS_KEY, Operator, PLACED_PREFIX, Row,
        };
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let (page, other, _) = coil_with_contacts(&mut s);
        let visible = |s: &AppState, rows: Vec<Row>| -> Vec<bool> {
            let f = Filter { rows };
            let doc = &s.session().unwrap().doc;
            [page, other]
                .iter()
                .map(|p| s.page_passes(&f, doc.get(*p).unwrap()))
                .collect()
        };
        let key = format!("{PLACED_PREFIX}{}", seized_core::function::DEFINITION_KEY);
        let coil = Row::Criterion(Criterion::new(&key, Operator::Equal, "coil*"));
        assert_eq!(visible(&s, vec![coil]), [true, false]);
        let found = Row::Criterion(Criterion::new(IN_RESULTS_KEY, Operator::Equal, "Yes"));
        assert_eq!(visible(&s, vec![found.clone()]), [false, false]);
        s.insert_into_results(&[other]).unwrap();
        assert_eq!(visible(&s, vec![found]), [false, true]);
        // The navigator applies the active filter.
        s.page_filter.active = Some((
            "coils".into(),
            Filter {
                rows: vec![Row::Criterion(Criterion::new(
                    &key,
                    Operator::Equal,
                    "coil*",
                ))],
            },
        ));
        let doc = &s.session().unwrap().doc;
        assert!(s.page_visible(doc.get(page).unwrap()));
        assert!(!s.page_visible(doc.get(other).unwrap()));
    }

    #[test]
    fn the_device_navigator_filters_functions() {
        // FUN-013: a filter on the function definition, by its name, and the
        // representation type, by its label.
        use seized_core::filter::{Criterion, Filter, Operator, Row};
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let (_, _, ids) = coil_with_contacts(&mut s);
        let shown = |s: &AppState| -> Vec<bool> {
            let doc = &s.session().unwrap().doc;
            ids.iter()
                .map(|id| s.function_visible(doc.get(*id).unwrap()))
                .collect()
        };
        assert_eq!(shown(&s), [true, true, true], "no filter");
        let criterion = |key: &str, value: &str| Filter {
            rows: vec![Row::Criterion(Criterion::new(key, Operator::Equal, value))],
        };
        s.function_filter.active = Some((
            "coils".into(),
            criterion(seized_core::function::DEFINITION_KEY, "coil*"),
        ));
        assert_eq!(shown(&s), [true, false, false]);
        s.function_filter.active = Some((
            "multi-line".into(),
            criterion(seized_core::function::REPRESENTATION_KEY, "Multi-line"),
        ));
        assert_eq!(shown(&s), [true, true, true]);
    }

    #[test]
    fn replacing_never_touches_a_function_definition() {
        // The definition is found by its name, but its property holds a key: replacing in
        // every entry leaves it alone.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let coil = s
            .place_symbol(
                page,
                pt(100.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        let key = |s: &crate::state::AppState| {
            s.session()
                .unwrap()
                .doc
                .get(coil)
                .unwrap()
                .text(seized_core::function::DEFINITION_KEY)
                .to_string()
        };
        let before = key(&s);
        let d = FindDialog {
            term: "coil".into(),
            ..Default::default()
        };
        assert!(s.run_find(&d).unwrap() >= 1);
        assert!(
            s.results
                .hits
                .iter()
                .any(|h| h.key == seized_core::function::DEFINITION_KEY)
        );
        s.results.selected = (0..s.results.hits.len()).collect();
        s.replace_in_results(&ReplaceDialog {
            find: "coil".into(),
            with: "X".into(),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(key(&s), before);
    }
}
