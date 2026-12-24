//! Automatic interpretation of enclosure logic in the application (T8.14, ADR-0132; spec
//! P3D-034): the templates chosen among the open projects and the parts with 3D macros, the
//! matching results, and the chosen template applied to the selected items.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::command::{Change, apply_raw};
use seized_core::interpret3d as ip;
use seized_core::object::{Document, Object, ObjectId};
use seized_core::placement3d as p3;
use seized_geom::view3d::Vec3;

use crate::filter_ui::{NavList, nav_selector};
use crate::i18n::I18n;
use crate::state::AppState;
use crate::wiring_commands3d_ui::Framed;

/// The local bounds of models, by hash.
type ModelBounds = HashMap<String, (Vec3, Vec3)>;

/// A template as chosen in the dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// A layout space, an enclosure or a panel of an open project.
    Item { project: PathBuf, id: ObjectId },
    /// The 3D macro of a part.
    Part {
        part: String,
        path: PathBuf,
        letter: Option<char>,
    },
}

/// The template dialog, and the results of the similarity check.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InterpretDialog {
    /// The items to interpret.
    items: Vec<ObjectId>,
    parts_tab: bool,
    find: String,
    pub chosen: Vec<Source>,
    /// The templates by similarity, and the one picked.
    pub results: Option<(Vec<Found>, usize)>,
    error: Option<String>,
}

/// A row of the matching results.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub source: Source,
    pub designation: String,
    pub definition: String,
    /// The similarity in percent.
    pub quota: f64,
}

/// What a template was read as.
struct Loaded<'a> {
    doc: std::borrow::Cow<'a, Document>,
    root: Option<ObjectId>,
    models: ModelBounds,
}

/// The box of item `o` of `doc`: that of its model, else its stored size.
fn bounds_of(doc: &Document, models: &ModelBounds, o: &Object) -> Option<(Vec3, Vec3)> {
    let of_model = models.get(o.text(p3::MODEL_KEY)).copied();
    of_model.or_else(|| seized_core::collision3d::stored_bounds(doc, o))
}

/// The name of item `o`'s function definition.
fn definition_of(o: &Object) -> String {
    let d = seized_core::function::Function(o).definition();
    d.map(|d| d.name().to_string()).unwrap_or_default()
}

impl AppState {
    /// Automatic interpretation of the selected items (P3D-034): asks for the templates.
    pub(crate) fn ask_interpretation(&mut self) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let ids = self.selection3d.iter().copied();
        let items: Vec<ObjectId> = ids
            .filter(|id| doc.get(*id).is_some_and(p3::is_item))
            .collect();
        if items.is_empty() {
            return Err("Select the imported items".into());
        }
        self.interpret = Some(InterpretDialog {
            items,
            ..InterpretDialog::default()
        });
        Ok(())
    }

    /// The bounds of the models of `objects`, read from project `path` where they are not
    /// drawn already.
    fn model_bounds<'a>(
        &self,
        path: &Path,
        objects: impl Iterator<Item = &'a Object>,
    ) -> ModelBounds {
        let mut out = ModelBounds::new();
        for hash in objects.map(|o| o.text(p3::MODEL_KEY)) {
            if hash.is_empty() || out.contains_key(hash) {
                continue;
            }
            let bounds = match self.models3d.get(hash) {
                Some(m) => m.bounds(),
                None => {
                    let m = seized_store::models::load(path, hash).ok();
                    m.and_then(|m| m.bounds())
                }
            };
            out.extend(bounds.map(|b| (hash.to_string(), b)));
        }
        out
    }

    fn load_template(&self, source: &Source) -> Result<Loaded<'_>, String> {
        match source {
            Source::Item { project, id } => {
                let p = self
                    .open_projects()
                    .find(|p| p.path == *project)
                    .ok_or("The project of the template is closed")?;
                let doc = &p.session.doc;
                let o = doc.get(*id).ok_or("The template no longer exists")?;
                let space = p3::layout_space_of(doc, o).unwrap_or(*id);
                let models = self.model_bounds(&p.path, p3::items_in(doc, space).into_iter());
                Ok(Loaded {
                    doc: std::borrow::Cow::Borrowed(doc),
                    root: Some(*id),
                    models,
                })
            }
            Source::Part { path, letter, .. } => {
                let stored = crate::macro3d_ui::read_macro(path, *letter)?;
                let mut doc = Document::new();
                apply_raw(
                    &mut doc,
                    stored.objects.into_iter().map(Change::Insert).collect(),
                );
                let models = stored.models.into_iter();
                Ok(Loaded {
                    doc: std::borrow::Cow::Owned(doc),
                    root: None,
                    models: models
                        .filter_map(|(hash, m)| Some((hash, m.bounds()?)))
                        .collect(),
                })
            }
        }
    }

    /// Compares `items` with the templates `sources`: the most similar first, at most ten.
    pub(crate) fn rank_templates(
        &self,
        items: &[ObjectId],
        sources: &[Source],
    ) -> Result<Vec<Found>, String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        let doc = &p.session.doc;
        let own = self.model_bounds(&p.path, items.iter().filter_map(|id| doc.get(*id)));
        let loaded: Vec<Loaded> = sources
            .iter()
            .map(|s| self.load_template(s))
            .collect::<Result<_, _>>()?;
        type Box3<'a> = Box<dyn Fn(&Object) -> Option<(Vec3, Vec3)> + 'a>;
        let bounds: Vec<Box3> = loaded
            .iter()
            .map(|l| -> Box3 { Box::new(|o| bounds_of(&l.doc, &l.models, o)) })
            .collect();
        let templates: Vec<ip::Template> = loaded
            .iter()
            .zip(&bounds)
            .map(|(l, b)| ip::Template {
                doc: &l.doc,
                root: l.root,
                bounds: b.as_ref(),
            })
            .collect();
        let ranked = ip::rank(doc, items, &templates, &|o| bounds_of(doc, &own, o));
        Ok(ranked
            .into_iter()
            .map(|(k, quota)| {
                let (designation, definition) = self.described(&sources[k], &loaded[k]);
                Found {
                    source: sources[k].clone(),
                    designation,
                    definition,
                    quota,
                }
            })
            .collect())
    }

    /// The full designation of a template, or its part number, and its function definition.
    fn described(&self, source: &Source, l: &Loaded<'_>) -> (String, String) {
        let root = l.root.and_then(|id| l.doc.get(id));
        match (source, root) {
            (Source::Part { part, .. }, _) => {
                let mut all = l.doc.of_class(seized_core::function::CLASS);
                let top = all.find(|o| o.parent.is_none_or(|p| l.doc.get(p).is_none()));
                (part.clone(), top.map(definition_of).unwrap_or_default())
            }
            (_, Some(o)) if p3::is_item(o) => {
                let space = p3::layout_space_of(&l.doc, o).and_then(|s| l.doc.get(s));
                let space = space.map(seized_core::layout_space::label);
                let item = seized_core::devices3d::label(&l.doc, o);
                let full = format!("{} / {item}", space.unwrap_or_default());
                (full, definition_of(o))
            }
            (_, Some(o)) => (seized_core::layout_space::label(o), String::new()),
            (_, None) => Default::default(),
        }
    }

    /// Applies template `source` to `items` (P3D-034); the ones left unassigned stay
    /// selected, to be defined by hand.
    pub(crate) fn apply_interpretation(
        &mut self,
        items: &[ObjectId],
        source: &Source,
    ) -> Result<ip::Applied, String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        let doc = &p.session.doc;
        let own = self.model_bounds(&p.path, items.iter().filter_map(|id| doc.get(*id)));
        let loaded = self.load_template(source)?;
        let template = ip::Template {
            doc: &loaded.doc,
            root: loaded.root,
            bounds: &|o| bounds_of(&loaded.doc, &loaded.models, o),
        };
        let (applied, changes) = ip::apply(doc, items, &template, &|o| bounds_of(doc, &own, o))?;
        drop(loaded);
        self.commit_3d("Automatic interpretation", changes)?;
        self.selection3d = applied.unassigned.clone();
        self.status = match applied.unassigned.len() {
            0 => self.i18n.tr("All items were interpreted").to_string(),
            n => format!(
                "{} {n}",
                self.i18n.tr("Items left to be defined by hand, selected:")
            ),
        };
        Ok(applied)
    }

    /// OK in the template dialog: one template is applied, several are compared first.
    pub(crate) fn interpret(&mut self, d: &mut InterpretDialog) -> Result<bool, String> {
        let source = match (&d.results, &d.chosen[..]) {
            (Some((found, k)), _) => found.get(*k).map(|f| f.source.clone()),
            (None, [one]) => Some(one.clone()),
            (None, several) => {
                if !several.is_empty() {
                    d.results = Some((self.rank_templates(&d.items, several)?, 0));
                    return Ok(false);
                }
                None
            }
        };
        let source = source.ok_or("Choose a template")?;
        self.apply_interpretation(&d.items, &source)?;
        Ok(true)
    }

    /// The parts with a 3D macro, by product group: number, macro file and variant.
    fn parts_with_macros(&self) -> BTreeMap<String, Vec<(String, PathBuf, Option<char>)>> {
        let mut out: BTreeMap<String, Vec<_>> = BTreeMap::new();
        let central = self.parts.as_ref().map(|p| &p.session.doc);
        let own = self.session().map(|s| &s.doc);
        let fmt = self.display_format();
        let mut seen = std::collections::HashSet::new();
        for part in central
            .into_iter()
            .chain(own)
            .flat_map(|d| d.of_class(seized_core::parts::CLASS))
        {
            let Some(m) = seized_core::part_macro::graphical(part) else {
                continue;
            };
            let (path, letter) = self.macro_location(&m);
            let label = seized_core::parts::Part(part).label();
            let kind = seized_core::macros::Kind::of_path(&path);
            if kind == Some(seized_core::macros::Kind::Layout3d) && seen.insert(label.clone()) {
                let key = seized_core::parts::GROUP_KEY;
                let group = seized_core::parts_tree::group_label(part, key, &fmt);
                out.entry(self.i18n.tr(&group).to_string())
                    .or_default()
                    .push((label, path, letter));
            }
        }
        for v in out.values_mut() {
            v.sort();
        }
        out
    }
}

/// The dialog of the automatic interpretation (P3D-034).
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.interpret.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut answer = None;
    let title = match d.results {
        Some(_) => "Matching results",
        None => "Automatic interpretation",
    };
    egui::Window::new(i.tr(title))
        .id(egui::Id::unique("interpret3d"))
        .open(&mut open)
        .default_size([520.0, 420.0])
        .show(ctx, |ui| {
            match &mut d.results {
                Some((found, picked)) => results_ui(ui, &i, found, picked),
                None => templates_ui(state, ui, &i, &mut d),
            }
            crate::backstage::show_error(ui, &d.error);
            answer = crate::app::ok_cancel(ui, &i, "OK");
        });
    let keep = match answer {
        Some(true) => match state.interpret(&mut d) {
            Ok(done) => {
                d.error = None;
                !done
            }
            Err(e) => {
                d.error = Some(e);
                true
            }
        },
        // Cancel in the results goes back to the templates.
        Some(false) => d.results.take().is_some(),
        None => true,
    };
    if open && keep {
        state.interpret = Some(d);
    }
}

fn results_ui(ui: &mut egui::Ui, i: &I18n, found: &[Found], picked: &mut usize) {
    egui::Grid::new("interpret3d_results")
        .num_columns(3)
        .striped(true)
        .show(ui, |ui| {
            for title in ["Full item designation", "Function definition", "Quota"] {
                ui.strong(i.tr(title));
            }
            ui.end_row();
            for (k, f) in found.iter().enumerate() {
                ui.selectable_value(picked, k, &f.designation);
                ui.label(i.tr(&f.definition));
                ui.label(format!("{:.0} %", f.quota));
                ui.end_row();
            }
        });
}

fn tick(ui: &mut egui::Ui, chosen: &mut Vec<Source>, source: Source, label: &str) {
    let mut on = chosen.contains(&source);
    if ui.checkbox(&mut on, label).changed() {
        match on {
            true => chosen.push(source),
            false => chosen.retain(|c| *c != source),
        }
    }
}

fn templates_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut InterpretDialog) {
    ui.horizontal(|ui| {
        ui.selectable_value(&mut d.parts_tab, false, i.tr("Project-specific"));
        ui.selectable_value(&mut d.parts_tab, true, i.tr("Part-specific"));
    });
    ui.separator();
    if !d.parts_tab {
        nav_selector(state, ui, NavList::Interpretation);
    }
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut d.find).labelled_by(l.id);
    });
    let find = d.find.to_lowercase();
    let shown = |label: &str| label.to_lowercase().contains(&find);
    egui::ScrollArea::vertical()
        .id_salt("interpret3d_templates")
        .max_height(260.0)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            if d.parts_tab {
                parts_ui(state, ui, d, shown);
            } else {
                projects_ui(state, ui, d, shown);
            }
        });
    ui.separator();
    ui.label(format!("{} {}", i.tr("Chosen templates:"), d.chosen.len()));
    let mut remove = None;
    egui::Grid::new("interpret3d_chosen")
        .num_columns(3)
        .show(ui, |ui| {
            for (k, c) in d.chosen.iter().enumerate() {
                let Source::Part { part, path, .. } = c else {
                    continue;
                };
                ui.label(part);
                ui.label(path.file_name().unwrap_or_default().to_string_lossy());
                if ui.small_button(i.tr("Remove")).clicked() {
                    remove = Some(k);
                }
                ui.end_row();
            }
        });
    if let Some(k) = remove {
        d.chosen.remove(k);
    }
}

/// The layout spaces of the open projects with their enclosures and panels.
fn projects_ui(
    state: &AppState,
    ui: &mut egui::Ui,
    d: &mut InterpretDialog,
    shown: impl Fn(&str) -> bool,
) {
    let filtered = state.nav_filtered(NavList::Interpretation);
    for p in state.open_projects() {
        let doc = &p.session.doc;
        let name = p.path.file_stem().unwrap_or_default().to_string_lossy();
        egui::CollapsingHeader::new(name)
            .id_salt(&p.path)
            .default_open(true)
            .show(ui, |ui| {
                for (space, below) in ip::templates(doc, &d.items) {
                    let source = |id| Source::Item {
                        project: p.path.clone(),
                        id,
                    };
                    let label = seized_core::layout_space::label(space);
                    let below: Vec<(ObjectId, String)> = below
                        .into_iter()
                        .filter(|o| state.nav_passes(NavList::Interpretation, o))
                        .map(|o| (o.id, seized_core::devices3d::label(doc, o)))
                        .filter(|(_, item)| shown(&label) || shown(item))
                        .collect();
                    if below.is_empty() && (filtered || !shown(&label)) {
                        continue;
                    }
                    tick(ui, &mut d.chosen, source(space.id), &label);
                    for (id, item) in below {
                        ui.horizontal(|ui| {
                            ui.add_space(20.0);
                            tick(ui, &mut d.chosen, source(id), &item);
                        });
                    }
                }
            });
    }
}

/// The parts that have a 3D macro.
fn parts_ui(
    state: &AppState,
    ui: &mut egui::Ui,
    d: &mut InterpretDialog,
    shown: impl Fn(&str) -> bool,
) {
    let groups = state.parts_with_macros();
    if groups.is_empty() {
        ui.weak(state.i18n.tr("No part has a 3D macro"));
    }
    for (group, parts) in groups {
        let parts: Vec<_> = parts.into_iter().filter(|p| shown(&p.0)).collect();
        if parts.is_empty() {
            continue;
        }
        egui::CollapsingHeader::new(group)
            .default_open(true)
            .show(ui, |ui| {
                for (part, path, letter) in parts {
                    let label = part.clone();
                    let source = Source::Part { part, path, letter };
                    tick(ui, &mut d.chosen, source, &label);
                }
            });
    }
}

pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::ActionDef;
    const INTERPRET: &str = "view3d.interpret";
    r.register(
        ActionDef::new(
            INTERPRET,
            "Automatic interpretation…",
            "Give the selected or framed items the definitions and logic of a similar enclosure or 3D macro",
        )
        .ui_only()
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, _| {
            s.start_framed(Framed::Interpretation)
                .map_err(crate::actions::fail)
        },
    );
    r.enabled_when(INTERPRET, |s| s.can_edit() && s.mouse_space().is_some());
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::mechanics3d as m3;

    #[test]
    fn items_are_interpreted_from_enclosures_and_from_the_macro_of_a_part() {
        // P3D-034 through the application: a panel imported apart takes the definition and
        // the surface of the best of two templates; one template alone is applied at once.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let mut sizes = [800.0, 400.0].map(|w| {
            let space = s.new_layout_space().unwrap();
            let kind = m3::EnclosureType::Component;
            s.place_enclosure(space, (w, 300.0, 1000.0), kind).unwrap();
            space
        });
        sizes.reverse();
        let own = s.project.as_ref().unwrap().path.clone();
        let other = s.new_layout_space().unwrap();
        let import = |s: &mut AppState, space: ObjectId| {
            let free = s.place_free_panel(space, (744.0, 944.0, 3.0)).unwrap();
            let doc = &s.session().unwrap().doc;
            let mut c: Vec<Change> = seized_core::logic3d::of_item(doc, free)
                .into_iter()
                .map(|o| Change::Remove(o.id))
                .collect();
            c.push(Change::set(
                free,
                p3::NAME_KEY,
                seized_core::value::Value::Text("Solid 1".into()),
            ));
            s.commit_sizes_3d("import", c).unwrap();
            free
        };
        let free = import(&mut s, other);
        assert!(s.ask_interpretation().is_err(), "nothing selected");
        s.selection3d = vec![free];
        s.ask_interpretation().unwrap();
        let mut d = s.interpret.take().unwrap();
        assert!(s.interpret(&mut d).is_err(), "no template chosen");
        d.chosen = sizes
            .iter()
            .map(|id| Source::Item {
                project: own.clone(),
                id: *id,
            })
            .collect();
        assert!(!s.interpret(&mut d).unwrap(), "the results are shown first");
        let (found, _) = d.results.clone().unwrap();
        assert_eq!(found[0].source, d.chosen[1], "the wide one is more similar");
        assert!(found[0].quota > found[1].quota);
        assert!(s.interpret(&mut d).unwrap());
        let doc = &s.session().unwrap().doc;
        let o = doc.get(free).unwrap();
        assert_eq!(o.text(p3::NAME_KEY), "Mounting panel");
        assert!(!seized_core::logic3d::of_item(doc, free).is_empty());
        let node = o.parent.unwrap();
        assert_eq!(doc.get(node).unwrap().text(p3::NAME_KEY), "Enclosure");

        // The panel saved as a 3D macro is the template of the next one, without a node.
        let file = tmp.path().join("Panel.sschlm");
        crate::macro3d_ui::tests::save_as(&mut s, &[free], &file, 'A', Vec3::default());
        let third = s.new_layout_space().unwrap();
        let next = import(&mut s, third);
        let source = Source::Part {
            part: "P1".into(),
            path: file,
            letter: None,
        };
        let applied = s.apply_interpretation(&[next], &source).unwrap();
        assert_eq!((applied.enclosure, applied.unassigned.len()), (None, 0));
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.get(next).unwrap().parent, Some(third));
        assert!(!seized_core::logic3d::of_item(doc, next).is_empty());
    }
}
