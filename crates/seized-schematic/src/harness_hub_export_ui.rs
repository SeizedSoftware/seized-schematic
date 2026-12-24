//! Export to the schematic (spec HWS-049): choosing what is exported in a table with filters,
//! the file and its options, and what came of it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::harness_hub::{self as hh, Filter, Item, Kind, Source, State};
use seized_core::harness_hub_views::{self as hv, HubFilter, Row, What};
use seized_core::harness_schematic_export as hse;
use seized_core::object::{Document, ObjectId};

use crate::harness_hub_tree_ui::{Tree, heading};
use crate::harness_hub_ui::HubWindow;
use crate::harness_library_ui::Ask;
use crate::i18n::I18n;
use crate::state::AppState;

const TABLE: &str = "harness_hub_export";
const TITLES: [&str; 5] = [
    "Devices",
    "Type",
    "Wire harness",
    "Cable unit",
    "Part number",
];

/// Where the export is (HWS-049).
#[derive(Debug, Clone, Default, PartialEq)]
enum Page {
    #[default]
    Selection,
    File,
    /// The file written, and what is to be said of it.
    Results(PathBuf, Vec<String>),
}

/// The export to the schematic (HWS-049).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Export {
    page: Page,
    pub selected: BTreeSet<ObjectId>,
    pub prototypes: bool,
    pub save: bool,
    pub path: String,
    tree: Tree,
    /// The conditions of Edit filter, and whether they are shown.
    filter: HubFilter,
    editing: bool,
    /// The column sorted by, other than the first.
    sort: crate::table::Sort,
    message: Option<String>,
}

impl AppState {
    /// The export dialog's start (HWS-049): the open document's candidates, preselected by
    /// their Export to schematic flag.
    pub fn harness_export_draft(&self, prototypes: bool) -> Result<Export, String> {
        let document = self.required_harness_document()?;
        let doc = self.project_doc()?;
        let selected = hse::candidates(doc, document, prototypes)
            .into_iter()
            .filter(|c| doc.get(*c).is_some_and(|o| hse::exported(doc, o)))
            .collect();
        Ok(Export {
            selected,
            prototypes,
            save: true,
            ..Export::default()
        })
    }

    /// Export to schematic (HWS-049): writes the selection to exchange file `path` and, with
    /// save, the selection into the flags. Returns what is to be said of it.
    pub fn export_harness_to_schematic(
        &mut self,
        path: &Path,
        d: &Export,
    ) -> Result<Vec<String>, String> {
        let document = self.required_harness_document()?;
        let doc = self.project_doc()?;
        let name = self.project.as_ref().map(|p| p.name()).unwrap_or_default();
        let offered = hse::candidates(doc, document, d.prototypes);
        let selected: Vec<ObjectId> = offered
            .into_iter()
            .filter(|c| d.selected.contains(c))
            .collect();
        // HWS-046: what is marked for deletion in the hub goes back marked.
        let items = self.harness_hub_items();
        let marks = hv::Marks::of(doc, document, &items);
        let marked: Vec<Item> = items
            .into_iter()
            .filter(|i| i.object.is_none() && marks.marked.contains(&i.key))
            .collect();
        let empty = Source::default();
        let source = self.harness_hub.as_ref().map_or(&empty, |h| &h.source);
        let (file, cs) = hse::export(
            doc,
            document,
            &name,
            &selected,
            (source, &marked),
            d.prototypes,
            d.save,
        );
        let mut said = vec![format!(
            "{} {} / {}",
            self.i18n.tr("Exported functions / connections:"),
            file.functions.len(),
            file.connections.len()
        )];
        let left = hse::without_ends(doc, &selected);
        if !left.is_empty() {
            let names: Vec<&str> = left
                .iter()
                .filter_map(|id| doc.get(*id))
                .map(|o| o.text(seized_core::harness_doc::NAME_KEY))
                .collect();
            said.push(format!(
                "{} {}",
                self.i18n
                    .tr("Not exported, a device at an end is not selected:"),
                names.join(", ")
            ));
        }
        let nameless = file
            .functions
            .iter()
            .filter(|f| !f.dt.starts_with(['=', '+', '-']))
            .map(|f| f.dt.as_str())
            .collect::<Vec<_>>();
        if !nameless.is_empty() {
            said.push(format!(
                "{} {}",
                self.i18n
                    .tr("Without a full device tag, new to the schematic:"),
                nameless.join(", ")
            ));
        }
        std::fs::write(path, file.write()).map_err(|e| format!("{}: {e}", path.display()))?;
        if !cs.is_empty() {
            self.harness_project_commit("Export to schematic", cs)?;
        }
        Ok(said)
    }
}

/// What is placed in `document`, as the hub's items: the source's filter does not matter here.
fn placed(state: &AppState, doc: &Document, document: ObjectId) -> Vec<Item> {
    let all = Filter {
        existing: true,
        ..crate::harness_hub_sources_ui::everything()
    };
    let empty = Source::default();
    let source = state.harness_hub.as_ref().map_or(&empty, |h| &h.source);
    let mut items = hh::items(source, &all, doc, document);
    items.retain(|i| i.object.is_some());
    let known: BTreeSet<ObjectId> = items.iter().filter_map(|i| i.object).collect();
    let now = seized_core::harness_hub_placed::Placed::of(doc, document);
    for id in hse::candidates(doc, document, true) {
        let Some(o) = doc.get(id).filter(|_| !known.contains(&id)) else {
            continue;
        };
        let (harness, unit) = now.groups(o);
        items.push(Item {
            key: hh::item_key(o),
            label: hse::device_tag(o).to_string(),
            parent: None,
            harness: harness.to_string(),
            unit: unit.to_string(),
            space: String::new(),
            kind: Kind::Object(id),
            state: State::Added,
            misplaced: Vec::new(),
            object: Some(id),
        });
    }
    items
}

/// The text of `it` in column `c`.
fn cell(i: &I18n, doc: &Document, it: &Item, c: usize) -> String {
    match c {
        0 => it.label.clone(),
        1 => i.tr(crate::harness_hub_ui::type_label(doc, it)).to_string(),
        2 => it.harness.clone(),
        3 => it.unit.clone(),
        _ => it
            .object
            .and_then(|id| doc.get(id))
            .map_or(String::new(), |o| {
                seized_core::harness_doc::part_of(o).0.to_string()
            }),
    }
}

/// The items the text filter over every column, the columns' own and the conditions leave, with
/// what they are under.
fn kept(
    i: &I18n,
    doc: &Document,
    items: Vec<Item>,
    d: &Export,
    text: &str,
    columns: &BTreeMap<String, String>,
) -> Vec<Item> {
    let text = text.trim().to_lowercase();
    let has = |cell: &str, t: &str| cell.to_lowercase().contains(&t.trim().to_lowercase());
    let mut wanted: BTreeSet<String> = items
        .iter()
        .filter(|it| d.filter.admits(doc, it))
        .filter(|it| {
            let cells: Vec<String> = (0..TITLES.len()).map(|c| cell(i, doc, it, c)).collect();
            (text.is_empty() || cells.iter().any(|c| has(c, &text)))
                && TITLES
                    .iter()
                    .zip(&cells)
                    .all(|(t, c)| columns.get(*t).is_none_or(|f| has(c, f)))
        })
        .map(|it| it.key.clone())
        .collect();
    // What an item is under is listed before it.
    for it in items.iter().rev() {
        if wanted.contains(&it.key)
            && let Some(p) = &it.parent
        {
            wanted.insert(p.clone());
        }
    }
    items
        .into_iter()
        .filter(|it| wanted.contains(&it.key))
        .collect()
}

/// The export (HWS-049).
pub fn window(
    state: &AppState,
    ctx: &egui::Context,
    i: &I18n,
    w: &mut HubWindow,
    ask: &mut Option<Ask>,
) {
    let Some(d) = &mut w.export else { return };
    let (Ok(doc), Some(document)) = (state.project_doc(), state.open_harness_document_id()) else {
        w.export = None;
        return;
    };
    let mut open = true;
    let mut close = false;
    egui::Window::new(i.tr("Export to schematic"))
        .id(egui::Id::unique("harness_hub_export"))
        .open(&mut open)
        .default_size([640.0, 460.0])
        .show(ctx, |ui| {
            egui::Panel::bottom("harness_hub_export_buttons").show(ui, |ui| {
                ui.horizontal(|ui| buttons(ui, i, d, ask, &mut close));
            });
            if let Some(m) = &d.message {
                ui.colored_label(ui.visuals().warn_fg_color, m);
            }
            match d.page.clone() {
                Page::Selection => selection(state, ui, i, (doc, document), d, ask),
                Page::File => file(state, ui, i, d),
                Page::Results(path, said) => results(ui, i, &path, &said),
            }
        });
    if close || !open {
        w.export = None;
    }
}

fn buttons(ui: &mut egui::Ui, i: &I18n, d: &mut Export, ask: &mut Option<Ask>, close: &mut bool) {
    match d.page {
        Page::Selection => {
            if ui
                .add_enabled(!d.selected.is_empty(), egui::Button::new(i.tr("Continue")))
                .clicked()
            {
                d.page = Page::File;
            }
        }
        Page::File => {
            if ui.button(i.tr("Back")).clicked() {
                d.page = Page::Selection;
            }
            if ui
                .add_enabled(!d.path.trim().is_empty(), egui::Button::new(i.tr("Export")))
                .clicked()
            {
                let draft = d.clone();
                *ask = Some(Box::new(move |s: &mut AppState| {
                    let path = PathBuf::from(draft.path.trim());
                    let r = s.export_harness_to_schematic(&path, &draft);
                    if let Some(d) = s
                        .harness_hub_window
                        .as_mut()
                        .and_then(|w| w.export.as_mut())
                    {
                        match r {
                            Ok(said) => {
                                d.page = Page::Results(path, said);
                                d.message = None;
                            }
                            Err(e) => d.message = Some(e),
                        }
                    }
                    Ok(())
                }));
            }
        }
        Page::Results(..) => {
            if ui.button(i.tr("Close")).clicked() {
                *close = true;
            }
            return;
        }
    }
    if ui.button(i.tr("Cancel")).clicked() {
        *close = true;
    }
}

/// The first page: the parts table.
fn selection(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    (doc, document): (&Document, ObjectId),
    d: &mut Export,
    ask: &mut Option<Ask>,
) {
    let mut memory = state.table_memory(TABLE);
    let mut changed = false;
    if ui
        .checkbox(&mut d.prototypes, i.tr("Export rapid prototype parts"))
        .changed()
    {
        // Those that come in are selected as their flag says, those that go are not.
        let offered = hse::candidates(doc, document, d.prototypes);
        d.selected.retain(|c| offered.contains(c));
        if d.prototypes {
            let before = hse::candidates(doc, document, false);
            d.selected.extend(
                offered
                    .into_iter()
                    .filter(|c| !before.contains(c))
                    .filter(|c| doc.get(*c).is_some_and(|o| hse::exported(doc, o))),
            );
        }
    }
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Find")).id;
        ui.add(crate::widgets::text_field(&mut d.tree.arrange.text, 160.0))
            .labelled_by(l);
        ui.toggle_value(&mut d.editing, i.tr("Edit filter"));
    });
    let everything = placed(state, doc, document);
    if d.editing {
        ui.group(|ui| {
            crate::harness_hub_filter_ui::conditions(
                ui,
                i,
                doc,
                &everything,
                &mut d.filter.conditions,
            );
        });
    }
    ui.collapsing(i.tr("Column filters"), |ui| {
        ui.horizontal_wrapped(|ui| {
            for t in TITLES {
                let mut text = memory.filters.get(t).cloned().unwrap_or_default();
                let r = ui.add(crate::widgets::text_field(&mut text, 100.0).hint_text(i.tr(t)));
                if r.accessible_name(i.tr(t)).changed() {
                    changed = true;
                    if text.is_empty() {
                        memory.filters.remove(t);
                    } else {
                        memory.filters.insert(t.to_string(), text);
                    }
                }
            }
        });
    });
    let text = std::mem::take(&mut d.tree.arrange.text);
    let items = kept(i, doc, everything, d, &text, &memory.filters);
    let sort = d.sort.filter(|(c, _)| *c != 0);
    let rows = match sort {
        None => hv::rows(doc, &items, None, &d.tree.arrange),
        // By another column than the devices there is no tree.
        Some((c, down)) => {
            let mut order: Vec<usize> = (0..items.len()).collect();
            order.sort_by_cached_key(|k| {
                seized_core::harness_doc::natural(&cell(i, doc, &items[*k], c))
            });
            if down {
                order.reverse();
            }
            order
                .into_iter()
                .map(|k| Row {
                    what: What::Item(k),
                    depth: 0,
                    id: items[k].key.clone(),
                    below: Vec::new(),
                })
                .collect()
        }
    };
    let offered: BTreeSet<ObjectId> = hse::candidates(doc, document, d.prototypes)
        .into_iter()
        .collect();
    let with_prototypes: BTreeSet<ObjectId> =
        hse::candidates(doc, document, true).into_iter().collect();
    let titles = TITLES.map(|t| i.tr(t).to_string());
    let area = ui.available_rect_before_wrap();
    let shown = sort.or(Some((0, d.tree.arrange.descending)));
    let out = crate::table::show(
        ui,
        i,
        TABLE,
        &titles,
        shown,
        &mut memory,
        rows.len(),
        rows.iter().position(|r| d.tree.selected.contains(&r.id)),
        crate::table::Features {
            keyboard: true,
            hideable: (1..TITLES.len()).collect(),
            ..Default::default()
        },
        |ui, at, column| {
            let r = &rows[at];
            let it = match &r.what {
                What::Item(k) => Some(&items[*k]),
                What::Heading(_) => None,
            };
            if column > 0 {
                if let Some(it) = it {
                    ui.label(cell(i, doc, it, column));
                }
                return;
            }
            d.tree.indent(ui, r, !r.below.is_empty());
            // A heading stands for what is below it.
            let ids: Vec<ObjectId> = match it {
                Some(it) => it.object.into_iter().collect(),
                None => r.below.iter().filter_map(|k| items[*k].object).collect(),
            };
            let can: Vec<ObjectId> = ids.into_iter().filter(|x| offered.contains(x)).collect();
            let mut on = !can.is_empty() && can.iter().all(|x| d.selected.contains(x));
            let label = match (&r.what, it) {
                (What::Heading(h), _) => egui::RichText::new(heading(i, h)).strong(),
                (_, Some(it)) if can.is_empty() => egui::RichText::new(&it.label).weak(),
                (_, it) => egui::RichText::new(it.map_or("", |x| x.label.as_str())),
            };
            let why = it.filter(|_| can.is_empty()).map(|it| {
                if it.object.is_some_and(|x| with_prototypes.contains(&x)) {
                    "A rapid prototype: exported with Export rapid prototype parts"
                } else {
                    "Exported with what it is on"
                }
            });
            let checked = ui.add_enabled(!can.is_empty(), egui::Checkbox::without_text(&mut on));
            let name = it.map_or(String::new(), |x| x.label.clone());
            if checked.accessible_name(name).changed() {
                for x in can {
                    if on {
                        d.selected.insert(x);
                    } else {
                        d.selected.remove(&x);
                    }
                }
            }
            let mut resp = ui.selectable_label(d.tree.selected.contains(&r.id), label);
            if let Some(why) = why {
                resp = resp.on_hover_text(i.tr(why));
            }
            if resp.clicked() {
                let held = ui.input(|i| i.modifiers);
                d.tree.click(&rows, at, held);
            }
            resp.context_menu(|ui| {
                if ui.button(i.tr("Expand all")).clicked() {
                    d.tree.expand_all();
                    ui.close();
                }
                if ui.button(i.tr("Collapse all")).clicked() {
                    let all = hv::rows(doc, &items, None, &d.tree.unfolded());
                    d.tree.collapse_all(&all);
                    ui.close();
                }
            });
        },
    );
    if let Some(at) = out.cursor_row.filter(|r| *r < rows.len()) {
        d.tree.click(&rows, at, egui::Modifiers::NONE);
    }
    if let Some(sort) = out.sort_changed {
        match sort {
            Some((0, _)) | None => {
                d.tree.arrange.descending ^= d.sort.is_none();
                d.sort = None;
            }
            other => d.sort = other,
        }
    }
    d.tree.keys(ui, area, &|a| hv::rows(doc, &items, None, a));
    d.tree.arrange.text = text;
    if (out.memory_changed || changed) && ask.is_none() {
        *ask = Some(Box::new(move |s: &mut AppState| {
            s.set_table_memory(TABLE, memory);
            Ok(())
        }));
    }
}

/// The second page: the file and what becomes of the selection.
fn file(state: &AppState, ui: &mut egui::Ui, i: &I18n, d: &mut Export) {
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Exchange file")).id;
        ui.add(crate::widgets::text_field(&mut d.path, 320.0))
            .labelled_by(l);
        if ui.button(i.tr("Browse…")).clicked()
            && let Some(f) = state.picker.save_file(
                &state.projects_dir,
                "harness_export.json",
                crate::picker::FileKind::HarnessExchange,
            )
        {
            d.path = f.display().to_string();
        }
    });
    ui.checkbox(
        &mut d.save,
        i.tr("Save changes into all parts after export"),
    )
    .on_hover_text(i.tr("Export to schematic of each part becomes what was chosen for it here"));
}

/// The last page: what came of it and the file, whose path a double-click copies.
fn results(ui: &mut egui::Ui, i: &I18n, path: &Path, said: &[String]) {
    for s in said {
        ui.label(s);
    }
    ui.horizontal(|ui| {
        ui.label(i.tr("Exchange file"));
        let text = path.display().to_string();
        let r = ui
            .add(egui::Label::new(egui::RichText::new(&text).strong()).sense(egui::Sense::click()))
            .on_hover_text(i.tr("Double-click to copy"));
        if r.double_clicked() {
            ui.ctx().copy_text(text);
        }
    });
}
