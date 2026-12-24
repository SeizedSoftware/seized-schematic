//! The templates pages of views are generated from (P3D-054): their pages, and the Templates
//! tab of the management dialogs.

use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::command::Change;
use seized_core::filter::Filter;
use seized_core::format::Choice as _;
use seized_core::identifier::Block;
use seized_core::macros;
use seized_core::model_view::{self as mv, Kind, Settings, Style};
use seized_core::numbering::{self, Scheme, Schemes};
use seized_core::object::ObjectId;
use seized_core::page::{NaturalKey, PageRef, PageType};
use seized_core::trade::{self, Trade};
use seized_core::value::Value;
use seized_core::view_template::{
    self as vt, Description, Match, SETTING, TEMPLATE_KEY, Template, description_kinds,
};
use seized_core::{view_dimensions, view_schemes};
use seized_geom::view3d::Viewpoint;

use crate::filter_ui::{FilterTarget, NavList};
use crate::i18n::I18n;
use crate::state::AppState;

const FILTERS: FilterTarget = FilterTarget::Nav(NavList::LayoutSpaces);

/// The template being edited.
#[derive(Debug, Clone, PartialEq)]
pub struct Edited {
    name: String,
    /// The name as typed.
    renamed: String,
    template: Template,
    /// The selected element of the view's and the page's description.
    elements: [Option<usize>; 2],
}

impl Edited {
    fn new(name: String, template: Template) -> Edited {
        Edited {
            renamed: name.clone(),
            name,
            template,
            elements: [None; 2],
        }
    }
}

pub enum Ask {
    Select(String),
    New,
    Delete,
    Import,
    Export,
    Generate,
    Macro,
    Identifier(Block),
    /// Opens the filter dialog on the scheme named.
    Filter(String),
}

impl AppState {
    /// The view page templates (P3D-054).
    pub fn model_view_templates(&self) -> Schemes<Template> {
        numbering::read_schemes(&self.settings.text(SETTING))
    }

    fn store_view_templates(&mut self, all: &Schemes<Template>) -> Result<(), String> {
        self.set_setting(SETTING, Value::Text(numbering::write_schemes(all)))
    }

    /// Saves `template` under `name` in the project settings.
    pub fn save_model_view_template(
        &mut self,
        name: &str,
        template: &Template,
    ) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Enter a template name".into());
        }
        let mut all = self.model_view_templates();
        let scheme = Scheme {
            description: String::new(),
            value: template.clone(),
        };
        all.insert(name.to_string(), scheme);
        self.store_view_templates(&all)
    }

    pub fn delete_model_view_template(&mut self, name: &str) -> Result<(), String> {
        let mut all = self.model_view_templates();
        all.remove(name);
        self.store_view_templates(&all)
    }

    /// Stores what was changed of `edited`, under its new name when it got one; the views it
    /// generated follow.
    pub(super) fn keep_view_template(&mut self, edited: &mut Edited) -> Result<(), String> {
        let mut all = self.model_view_templates();
        if !self.can_edit() || !all.contains_key(&edited.name) {
            return Ok(());
        }
        let name = edited.renamed.trim().to_string();
        if name != edited.name {
            if name.is_empty() || all.contains_key(&name) {
                edited.renamed = edited.name.clone();
                return Err("Enter a template name not in use".into());
            }
            let scheme = all.remove(&edited.name).ok_or("Choose a template")?;
            all.insert(name.clone(), scheme);
            self.store_view_templates(&all)?;
            let doc = &self.session().ok_or("no project is open")?.doc;
            let changes: Vec<Change> = mv::views(doc)
                .into_iter()
                .filter(|v| v.text(TEMPLATE_KEY) == edited.name)
                .map(|v| Change::set(v.id, TEMPLATE_KEY, Value::Text(name.clone())))
                .collect();
            edited.name = name.clone();
            if !changes.is_empty() {
                self.commit_views("Template for model views", changes)?;
            }
        }
        if all.get(&name).is_some_and(|s| s.value != edited.template) {
            self.save_model_view_template(&name, &edited.template)?;
        }
        Ok(())
    }

    /// Generate report (P3D-054): a panel layout page per basic item `template` matches,
    /// numbered from its start page past the names taken, each with a view or with what the
    /// template's macro holds. With `replace`, an item the project already has such views of
    /// gets no new page: those views take the template's settings. Returns the pages
    /// generated or changed.
    pub fn generate_view_pages(
        &mut self,
        name: &str,
        template: &Template,
        replace: bool,
    ) -> Result<Vec<ObjectId>, String> {
        let fmt = self.display_format();
        let matches = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            template.matches(doc, &fmt)
        };
        if matches.is_empty() {
            return Err("The template's filter matches no item".into());
        }
        let mut pages = Vec::new();
        for m in matches {
            let existing: Vec<ObjectId> = match self.session() {
                Some(s) if replace => template
                    .existing(&s.doc, name, m, &fmt)
                    .into_iter()
                    .map(|o| o.id)
                    .collect(),
                _ => Vec::new(),
            };
            if existing.is_empty() {
                pages.push(self.generate_view_page(name, template, m)?);
                continue;
            }
            for id in existing {
                let doc = &self.session().ok_or("no project is open")?.doc;
                let view = doc.get(id).ok_or("no such model view")?;
                let old = Settings::of(view).ok_or("no such model view")?;
                pages.extend(view.parent);
                // Its format is the macro's, else the template's; labels moved by hand stay.
                let base = (!template.macro_file.is_empty()).then(|| old.clone());
                let mut s = template.settings(doc, m, base, &fmt);
                s.name = old.name;
                s.moved = old.moved;
                if template.functions.is_none() {
                    s.hidden = old.hidden;
                }
                self.set_generated_view(name, id, &s)?;
            }
        }
        pages.dedup();
        Ok(pages)
    }

    /// The views of every template, for project reports: those there are updated, missing
    /// ones made. A template nothing matches makes none.
    pub(crate) fn generate_template_views(&mut self) -> Result<(), String> {
        let all = self.model_view_templates();
        if all.is_empty() {
            return Ok(());
        }
        let fmt = self.display_format();
        self.progress.expect(all.len());
        for (name, t) in all {
            let doc = &self.session().ok_or("no project is open")?.doc;
            if !t.value.matches(doc, &fmt).is_empty() {
                self.generate_view_pages(&name, &t.value, true)?;
            }
            self.progress.step(&name)?;
        }
        Ok(())
    }

    /// Gives view `id` the settings template `name` asks for, and draws it anew.
    fn set_generated_view(
        &mut self,
        name: &str,
        id: ObjectId,
        settings: &Settings,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut changes = mv::set(doc, id, settings)?;
        changes.push(Change::set(id, TEMPLATE_KEY, Value::Text(name.into())));
        self.commit_views("Model view", changes)?;
        self.update_model_view(id)
    }

    /// The new page of `m`.
    fn generate_view_page(
        &mut self,
        name: &str,
        t: &Template,
        m: Match,
    ) -> Result<ObjectId, String> {
        let fmt = self.display_format();
        let mut structure = self.structure_of(None);
        let doc = &self.session().ok_or("no project is open")?.doc;
        for (block, value) in t.structure_of(doc, m) {
            match structure.iter_mut().find(|(b, _)| *b == block) {
                Some((_, v)) => *v = value,
                None => structure.push((block, value)),
            }
        }
        let description = t.describe(&t.description, doc, m, &fmt);
        let number = self.free_page_number(t.start_page.max(1), &structure);
        let file = (!t.macro_file.is_empty()).then(|| self.view_macro(&t.macro_file));
        let kind = match &file {
            Some(f) => {
                let doc = seized_store::macro_file::read(f)?;
                let (_, kind) = macros::header(&doc)
                    .ok_or_else(|| format!("{} is no macro file", f.display()))?;
                let first = macros::variants(&doc).into_iter().next();
                let variant = first.ok_or_else(|| format!("{} is empty", f.display()))?;
                Some((f, kind, variant))
            }
            None => None,
        };
        let page = match &kind {
            Some((file, macros::Kind::Page, variant)) => {
                let mut d = self.page_macro_paste(file, Some(variant.letter))?;
                let [row] = &mut d.rows[..] else {
                    return Err(format!("{} holds more than one page", file.display()));
                };
                row.name = number;
                if !description.is_empty() {
                    row.description = description;
                }
                for (b, v) in &mut row.structure {
                    if let Some((_, value)) = structure.iter().find(|(x, _)| x == b) {
                        *v = value.clone();
                    }
                }
                d.overwrite = false;
                let before = self.page_ids();
                self.unattended(|s| s.paste_pages(&d))?;
                let mut new = self.page_ids();
                new.retain(|p| !before.contains(p));
                *new.first().ok_or("The macro holds no page")?
            }
            _ => self.create_page_in(&number, PageType::PanelLayout, &description, &structure)?,
        };
        if let Some(trade) = t.trade {
            let set = Change::set(page, trade::PAGE_KEY, Value::Int(trade.code()));
            self.commit_views("Trade", vec![set])?;
        }
        match &kind {
            Some((_, macros::Kind::Page, _)) => {}
            Some((file, macros::Kind::Window | macros::Kind::Symbol, variant)) => {
                // Where it was saved, else with its handle at the frame's corner.
                let corner = t.frame().min;
                let at = variant.origin.unwrap_or(corner);
                self.unattended(|s| s.place_macro(file, variant.letter, page, at))?;
            }
            Some((file, macros::Kind::Layout3d, _)) => {
                return Err(format!("{} is a 3D macro", file.display()));
            }
            None => {
                let doc = &self.session().ok_or("no project is open")?.doc;
                let s = t.settings(doc, m, None, &fmt);
                let id = self.insert_model_view(page, t.frame(), &s)?;
                let made = Change::set(id, TEMPLATE_KEY, Value::Text(name.into()));
                self.commit_views("Insert model view", vec![made])?;
                return Ok(page);
            }
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        let views: Vec<ObjectId> = doc
            .children(page)
            .filter(|o| Settings::of(o).is_some_and(|s| Kind::of(&s) == t.kind))
            .map(|o| o.id)
            .collect();
        if views.is_empty() {
            return Err("The template's macro holds no view of this kind".into());
        }
        for id in views {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let base = doc.get(id).and_then(Settings::of);
            let mut s = t.settings(doc, m, base, &fmt);
            s.name = mv::next_name(doc);
            self.set_generated_view(name, id, &s)?;
        }
        Ok(page)
    }

    /// The first page name from `start` on that is free in `structure`.
    fn free_page_number(&self, start: u32, structure: &[(Block, String)]) -> String {
        let identifying = &self.page_structure.identifying;
        let value = |b: &Block| {
            let found = structure.iter().find(|(x, _)| x == b);
            found.map_or("", |(_, v)| v.as_str())
        };
        let taken: std::collections::HashSet<&str> = self
            .session()
            .into_iter()
            .flat_map(|s| s.doc.of_class(seized_core::props::class::PAGE))
            .filter(|p| identifying.iter().all(|b| p.text(b.key()) == value(b)))
            .map(|p| PageRef(p).name())
            .collect();
        (start..)
            .map(|n| n.to_string())
            .find(|n| !taken.contains(n.as_str()))
            .unwrap_or_default()
    }

    /// Where the macro a template names lies: in the macro folder, unless it says otherwise.
    fn view_macro(&self, file: &str) -> PathBuf {
        self.macros_dir.join(Path::new(file))
    }

    /// The names of the templates of `kind`, in order.
    fn model_view_template_names(&self, kind: Kind) -> Vec<String> {
        let mut names: Vec<String> = self
            .model_view_templates()
            .into_iter()
            .filter(|(_, t)| t.value.kind == kind)
            .map(|(n, _)| n)
            .collect();
        names.sort_by(|a, b| NaturalKey::new(a).cmp(&NaturalKey::new(b)));
        names
    }
}

/// Carries out `ask` of the Templates tab of `kind`.
pub fn answer(
    state: &mut AppState,
    kind: Kind,
    edited: &mut Option<Edited>,
    ask: Ask,
) -> Result<(), String> {
    match ask {
        Ask::Select(name) => {
            let found = state.model_view_templates().remove(&name);
            *edited = found.map(|t| Edited::new(name, t.value));
        }
        Ask::New => {
            let name = free_name(&state.model_view_templates(), "");
            let t = Template {
                kind,
                ..Template::default()
            };
            state.save_model_view_template(&name, &t)?;
            *edited = Some(Edited::new(name, t));
        }
        Ask::Delete => {
            if let Some(e) = edited.take() {
                state.delete_model_view_template(&e.name)?;
            }
        }
        Ask::Import => {
            let picked = state
                .picker
                .open_file(&state.projects_dir, crate::picker::FileKind::Scheme);
            let Some(path) = picked else { return Ok(()) };
            let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
            let (name, s) = numbering::import_scheme::<Template>(&text)?;
            if s.value.kind != kind {
                return Err("This template is for another kind of view".into());
            }
            let name = free_name(&state.model_view_templates(), &name);
            state.save_model_view_template(&name, &s.value)?;
            *edited = Some(Edited::new(name, s.value));
        }
        Ask::Export => {
            let e = edited.as_ref().ok_or("Choose a template")?;
            let picked = state.picker.save_file(
                &state.projects_dir,
                &format!("{}.toml", e.name),
                crate::picker::FileKind::Scheme,
            );
            if let Some(path) = picked {
                let scheme = Scheme {
                    description: String::new(),
                    value: e.template.clone(),
                };
                let text = numbering::export_scheme(&e.name, &scheme);
                std::fs::write(path, text).map_err(|e| e.to_string())?;
            }
        }
        Ask::Generate => {
            let e = edited.clone().ok_or("Choose a template")?;
            let pages = state.generate_view_pages(&e.name, &e.template, false)?;
            state.status = format!("{}: {}", state.i18n.tr("Pages generated"), pages.len());
        }
        Ask::Macro => {
            let picked = state
                .picker
                .open_file(&state.macros_dir, crate::picker::FileKind::Macro);
            if let (Some(path), Some(e)) = (picked, edited) {
                let inside = path.strip_prefix(&state.macros_dir).unwrap_or(&path);
                e.template.macro_file = inside.to_string_lossy().into_owned();
            }
        }
        Ask::Identifier(block) => {
            state.identifier_picker = Some(crate::filter_ui::IdentifierPicker::new(block));
        }
        Ask::Filter(scheme) => crate::filter_ui::edit_scheme(state, FILTERS, &scheme),
    }
    Ok(())
}

/// `name`, or while it is taken or empty the next number.
fn free_name(all: &Schemes<Template>, name: &str) -> String {
    if !name.is_empty() && !all.contains_key(name) {
        return name.to_string();
    }
    (1..)
        .map(|n: u32| n.to_string())
        .find(|n| !all.contains_key(n))
        .unwrap_or_default()
}

/// The Templates tab of the views of `kind`: the templates, and the selected one's properties.
pub fn tab(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    kind: Kind,
    edited: &mut Option<Edited>,
) -> Option<Ask> {
    let mut ask = None;
    let edit = state.can_edit();
    let chosen = edited.is_some();
    ui.horizontal(|ui| {
        for (on, label, make) in [
            (edit && chosen, "Generate report", Ask::Generate),
            (edit, "New", Ask::New),
            (edit && chosen, "Delete", Ask::Delete),
            (edit, "Import…", Ask::Import),
            (chosen, "Export…", Ask::Export),
        ] {
            if ui.add_enabled(on, egui::Button::new(i.tr(label))).clicked() {
                ask = Some(make);
            }
        }
    });
    let names = state.model_view_template_names(kind);
    egui::Panel::left(ui.scope_id().with("view_templates"))
        .default_size(160.0)
        .show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                for n in &names {
                    let on = edited.as_ref().is_some_and(|e| e.name == *n);
                    if ui.selectable_label(on, n).clicked() {
                        ask = Some(Ask::Select(n.clone()));
                    }
                }
            });
        });
    let Some(e) = edited else {
        ui.weak(i.tr("Choose a template"));
        return ask;
    };
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.add_enabled_ui(edit, |ui| {
            ask = fields(state, ui, i, e).or(ask.take());
        });
    });
    ask
}

fn fields(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, e: &mut Edited) -> Option<Ask> {
    let mut ask = None;
    let t = &mut e.template;
    let identifying = &state.page_structure.identifying;
    let mut structure: Vec<(Block, String)> = identifying
        .iter()
        .map(|b| {
            let stored = t.structure.iter().find(|(k, _)| k == b.key());
            (*b, stored.map(|(_, v)| v.clone()).unwrap_or_default())
        })
        .collect();
    let syntax = state.page_structure.syntax.clone();
    let filters: Vec<(String, Filter)> = state
        .filter_choice(FILTERS)
        .schemes
        .iter()
        .filter_map(|s| Some((s.name.clone(), Filter::from_values(&s.values).ok()?)))
        .collect();
    egui::Grid::new("view_template")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Name"));
            ui.text_edit_singleline(&mut e.renamed).labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Filter"));
            let none = i.tr("Off: a page per layout space");
            if let Some(name) = filter_choice(ui, i, l.id, none, &filters, &mut t.filter) {
                ask = Some(Ask::Filter(name));
            }
            ui.end_row();
            let l = ui.label(i.tr("Sorting"));
            let mut text = t.sorting.join("\n");
            let lines = crate::widgets::multiline(&mut text).desired_rows(2);
            let lines = ui.add(lines).labelled_by(l.id);
            if lines.on_hover_text(i.tr("One property per line")).changed() {
                t.sorting = text.split('\n').map(str::to_string).collect();
                if t.sorting == [""] {
                    t.sorting.clear();
                }
            }
            ui.end_row();
            if t.kind == Kind::ModelView {
                let l = ui.label(i.tr("Functions"));
                let none = i.tr("All");
                if let Some(name) = filter_choice(ui, i, l.id, none, &filters, &mut t.functions) {
                    ask = Some(Ask::Filter(name));
                }
                ui.end_row();
            }
            let l = ui.label(i.tr("Trade"));
            let shown = t.trade.map_or("(none)", Trade::name);
            egui::ComboBox::from_id_salt("mv_template_trade")
                .selected_text(i.tr(shown))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut t.trade, None, i.tr("(none)"));
                    for x in Trade::ALL {
                        ui.selectable_value(&mut t.trade, Some(*x), i.tr(x.name()));
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
        });
    let [view, page] = &mut e.elements;
    description(ui, i, "View description", &mut t.view_description, view);
    description(ui, i, "Page description", &mut t.description, page);
    egui::CollapsingHeader::new(i.tr("Pages"))
        .default_open(true)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Start page"));
                ui.add(egui::DragValue::new(&mut t.start_page).range(1..=99_999))
                    .labelled_by(l.id);
            });
            let picked = &mut state.picked_identifier;
            if let Some(b) = crate::app::structure_editor(ui, i, &mut structure, &syntax, picked) {
                ask = Some(Ask::Identifier(b));
            }
            t.structure = structure
                .iter()
                .filter(|(_, v)| !v.is_empty())
                .map(|(b, v)| (b.key().to_string(), v.clone()))
                .collect();
            ui.label(i.tr("Page sorting"));
            crate::reports_ui::sorting_blocks(ui, i, &mut t.page_sorting);
        });
    egui::CollapsingHeader::new(i.tr("Format"))
        .default_open(true)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Macro"));
                ui.text_edit_singleline(&mut t.macro_file)
                    .labelled_by(l.id)
                    .on_hover_text(i.tr(
                        "A window, symbol or page macro with a view, whose format the generated views take; empty: the format below",
                    ));
                let choose = ui.button("…").on_hover_text(i.tr("Choose the macro"));
                if choose.clicked() {
                    ask = Some(Ask::Macro);
                }
            });
            ui.add_enabled_ui(t.macro_file.is_empty(), |ui| {
                egui::Grid::new("view_template_format")
                    .num_columns(2)
                    .show(ui, |ui| format_fields(state, ui, i, t));
            });
        });
    ask
}

/// How a view generated without a macro looks.
fn format_fields(state: &AppState, ui: &mut egui::Ui, i: &I18n, t: &mut Template) {
    if t.kind == Kind::ModelView {
        let l = ui.label(i.tr("Viewpoint"));
        let shown = Viewpoint::from_code(&t.viewpoint).unwrap_or(Viewpoint::Front);
        egui::ComboBox::from_id_salt("mv_template_viewpoint")
            .selected_text(i.tr(shown.label()))
            .show_ui(ui, |ui| {
                for v in Viewpoint::ALL {
                    ui.selectable_value(&mut t.viewpoint, v.code().to_string(), i.tr(v.label()));
                }
            })
            .response
            .labelled_by(l.id);
        ui.end_row();
        let l = ui.label(i.tr("Style"));
        let shown = Style::from_code(t.style).unwrap_or(Style::HiddenLines);
        egui::ComboBox::from_id_salt("mv_template_style")
            .selected_text(i.tr(shown.label()))
            .show_ui(ui, |ui| {
                for v in Style::ALL {
                    ui.selectable_value(&mut t.style, v.code(), i.tr(v.label()));
                }
            })
            .response
            .labelled_by(l.id);
        ui.end_row();
    }
    let labeling = view_schemes::labeling_schemes(&state.settings).into_keys();
    let dimensioning = view_dimensions::schemes(&state.settings).into_keys();
    for (label, names, value) in [
        (
            "Item labeling",
            labeling.collect::<Vec<_>>(),
            &mut t.labeling,
        ),
        (
            "Automatic dimensioning",
            dimensioning.collect(),
            &mut t.dimensioning,
        ),
    ] {
        let l = ui.label(i.tr(label));
        let off = i.tr("Off");
        egui::ComboBox::from_id_salt(("mv_template_scheme", label))
            .selected_text(if value.is_empty() {
                off.to_string()
            } else {
                value.clone()
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(value, String::new(), off);
                for n in names {
                    ui.selectable_value(value, n.clone(), n);
                }
            })
            .response
            .labelled_by(l.id);
        ui.end_row();
    }
    ui.label(i.tr("Frame"));
    let (x, y, w, h) = &mut t.frame;
    ui.horizontal(|ui| {
        for (name, v) in [("X", x), ("Y", y), ("Width", w), ("Height", h)] {
            let b = ui.add(egui::DragValue::new(v).suffix(" mm"));
            crate::widgets::name_control(b, i.tr(name));
        }
    });
    ui.end_row();
}

/// One of the filter schemes of the layout space navigator, taken into the template; the name
/// of the scheme to edit, when asked for.
fn filter_choice(
    ui: &mut egui::Ui,
    i: &I18n,
    label: egui::Id,
    none: &str,
    filters: &[(String, Filter)],
    value: &mut Option<Filter>,
) -> Option<String> {
    let scheme = |f: &Filter| filters.iter().find(|(_, x)| x == f);
    let current = value
        .as_ref()
        .map(|f| scheme(f).map_or(i.tr("(as set)"), |(n, _)| n.as_str()));
    let mut edit = None;
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt(("mv_template_filter", label))
            .selected_text(current.unwrap_or(none))
            .show_ui(ui, |ui| {
                ui.selectable_value(value, None, none);
                for (name, f) in filters {
                    ui.selectable_value(value, Some(f.clone()), name);
                }
            })
            .response
            .labelled_by(label);
        let more = ui.button("…").on_hover_text(i.tr("Edit filters"));
        if more.clicked() {
            let named = value.as_ref().and_then(scheme);
            edit = Some(named.map(|(n, _)| n.clone()).unwrap_or_default());
        }
    });
    edit
}

/// A description: typed, or generated from elements.
fn description(
    ui: &mut egui::Ui,
    i: &I18n,
    title: &str,
    d: &mut Description,
    selected: &mut Option<usize>,
) {
    ui.horizontal(|ui| {
        let l = ui.label(i.tr(title));
        ui.add_enabled_ui(!d.automatic, |ui| {
            ui.text_edit_singleline(&mut d.text).labelled_by(l.id);
        });
        let automatic = ui.push_id(title, |ui| ui.checkbox(&mut d.automatic, i.tr("Automatic")));
        if automatic.inner.changed() && d.format.is_empty() {
            d.format = vt::standard_format();
        }
    });
    if d.automatic {
        ui.push_id(title, |ui| {
            egui::CollapsingHeader::new(i.tr("Format for automatic description")).show(ui, |ui| {
                let kinds = description_kinds();
                crate::form_editor::description_ui(ui, i, selected, &mut d.format, &kinds);
            });
        });
    }
}
